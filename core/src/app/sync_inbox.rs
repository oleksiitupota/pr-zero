//! Polls the host for the viewer's pull requests, announces what is new, keeps the inbox current.

use std::collections::BTreeMap;
use std::sync::PoisonError;

use serde::{Deserialize, Serialize};

use super::runs::{self, StateError};
use super::{list_runs, settings, Deps};
use crate::domain::inbox::{self, HiddenMark, Inbox, InboxOptions, InboxPr, InboxSnapshot};
use crate::domain::notify_diff;
use crate::domain::pr::{remote_slug, PrRef};
use crate::domain::run::Run;
use crate::domain::settings::{normalize_filter, with_repo, without_repo, Settings};
use crate::ports::git_host::{GitHostError, InboxScope};

const KEY: &str = "inbox";
const SCHEMA_VERSION: u32 = 2;
/// The version before the review queue; it is read as one with an empty queue.
const WITHOUT_QUEUE: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InboxError {
    #[error(transparent)]
    GitHost(#[from] GitHostError),
    #[error(transparent)]
    State(#[from] StateError),
    #[error("this pull request is not in the inbox")]
    UnknownPullRequest,
    #[error("this is not a repository or an owner name")]
    BadRepository,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InboxDocument {
    schema_version: u32,
    /// False until the first poll: what exists then is not news.
    seeded: bool,
    notified: Vec<String>,
    hidden: BTreeMap<String, HiddenMark>,
    /// Pull requests I meant to review, in the order I chose them.
    #[serde(default)]
    queue: Vec<String>,
}

impl Default for InboxDocument {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            seeded: false,
            notified: Vec::new(),
            hidden: BTreeMap::new(),
            queue: Vec::new(),
        }
    }
}

/// What one poll produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Synced {
    pub inbox: Inbox,
    /// A run's pull request moved on, or came back: the run list should be redrawn.
    pub runs_changed: bool,
}

pub async fn sync_inbox(deps: &Deps) -> Result<Synced, InboxError> {
    let settings = settings::load(deps)?;
    let scope = InboxScope {
        include_team_requests: settings.include_team_requests,
        only: settings.repo_filter.clone(),
        closed_since: inbox::closed_since(deps.clock.now(), deps.config.recently_closed_days),
    };
    let snapshot = deps.git_host.inbox(&scope).await?;
    let runs = runs::all(deps)?;

    load_details(deps, &snapshot).await;
    let runs_changed = list_runs::note_heads(deps, &snapshot, &runs);

    let (inbox, news) = {
        let _guard = deps
            .state_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut document = load(deps)?;
        inbox::prune_hidden(&mut document.hidden, &snapshot);
        let muted = &settings.muted_repos;
        // Events of muted repositories are remembered too, so un-muting does not replay them.
        let unmuted = Settings {
            muted_repos: Vec::new(),
            ..settings.clone()
        };
        let mut everything = build(deps, &snapshot, &document.hidden, &runs, &unmuted);
        // Pruned against every repository, so muting one does not empty the queue.
        document.queue = inbox::apply_queue(&mut everything, &document.queue);
        let events = notify_diff::events(&snapshot, &everything);
        let mut inbox = build(deps, &snapshot, &document.hidden, &runs, &settings);
        inbox::apply_queue(&mut inbox, &document.queue);
        let news: Vec<_> = events
            .iter()
            .filter(|event| document.seeded && !document.notified.contains(&event.id))
            .filter(|event| !muted.contains(&event.pr.slug()))
            .cloned()
            .collect();
        let ids = events.into_iter().map(|event| event.id);
        notify_diff::remember(&mut document.notified, ids, deps.config.max_notified_events);
        document.seeded = true;
        save(deps, &document)?;
        (inbox, news)
    };
    for event in &news {
        // A failed notification must not fail the poll; the inbox itself still shows the change.
        let _ = deps.notifier.notify(event);
    }
    *deps
        .inbox_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(snapshot);
    Ok(Synced {
        inbox,
        runs_changed,
    })
}

/// The inbox from the last poll, without asking the host; none before the first poll.
pub fn current_inbox(deps: &Deps) -> Result<Option<Inbox>, InboxError> {
    let Some(snapshot) = cached(deps) else {
        return Ok(None);
    };
    let settings = settings::load(deps)?;
    let runs = runs::all(deps)?;
    let document = load(deps)?;
    let mut inbox = build(deps, &snapshot, &document.hidden, &runs, &settings);
    inbox::apply_queue(&mut inbox, &document.queue);
    Ok(Some(inbox))
}

/// A review of this pull request has begun: it leaves the queue for good, whatever the run ends as.
pub fn unqueue_started(deps: &Deps, pr: &PrRef) -> Result<(), StateError> {
    let Some(snapshot) = cached(deps) else {
        return Ok(());
    };
    let others = snapshot.reviewed.iter().chain(&snapshot.requested);
    let Some(id) = others
        .filter(|other| &other.pr == pr)
        .map(|other| &other.id)
        .next()
    else {
        return Ok(());
    };
    let _guard = deps
        .state_lock
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut document = load(deps)?;
    if document.queue.contains(id) {
        document.queue.retain(|queued| queued != id);
        save(deps, &document)?;
    }
    Ok(())
}

/// Puts a pull request at the end of my review queue, or takes it out. Nothing is ever started from here.
pub fn set_queued(deps: &Deps, pr_id: &str, queued: bool) -> Result<Inbox, InboxError> {
    let inbox = current_inbox(deps)?.ok_or(InboxError::UnknownPullRequest)?;
    let waits = inbox
        .items
        .iter()
        .any(|item| item.id == pr_id && inbox::can_queue(item));
    if queued && !waits {
        return Err(InboxError::UnknownPullRequest);
    }
    {
        let _guard = deps
            .state_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut document = load(deps)?;
        document.queue.retain(|id| id != pr_id);
        if queued {
            document.queue.push(pr_id.to_owned());
        }
        save(deps, &document)?;
    }
    current_inbox(deps)?.ok_or(InboxError::UnknownPullRequest)
}

/// Hides a pull request until it changes, or brings it back.
pub fn set_hidden(deps: &Deps, pr_id: &str, hidden: bool) -> Result<Inbox, InboxError> {
    let snapshot = cached(deps).ok_or(InboxError::UnknownPullRequest)?;
    {
        let _guard = deps
            .state_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut document = load(deps)?;
        if hidden {
            let requested = snapshot.requested.iter().any(|pr| pr.id == pr_id);
            // The review search knows my reviews; prefer its copy, as the classification does.
            let pr = snapshot
                .reviewed
                .iter()
                .chain(&snapshot.requested)
                .find(|pr| pr.id == pr_id)
                .ok_or(InboxError::UnknownPullRequest)?;
            document
                .hidden
                .insert(pr_id.to_owned(), inbox::hidden_mark(pr, requested));
        } else {
            document.hidden.remove(pr_id);
        }
        save(deps, &document)?;
    }
    current_inbox(deps)?.ok_or(InboxError::UnknownPullRequest)
}

/// Shows a repository in the inbox again, or puts it aside for now.
pub fn set_repo_shown(deps: &Deps, repo: &str, shown: bool) -> Result<Inbox, InboxError> {
    settings::update(deps, |settings| settings.show_repo(repo, shown))?;
    current_inbox(deps)?.ok_or(InboxError::UnknownPullRequest)
}

/// A change to the list of repositories that are polled at all.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind", content = "repo")]
pub enum RepoListChange {
    /// "owner/repo", an owner, or a link to a repository.
    Add(String),
    Remove(String),
    /// Back to everything the host returns.
    Clear,
}

/// Edits the list; the caller polls again, since the list changes what the host is asked.
pub fn change_repo_list(deps: &Deps, change: RepoListChange) -> Result<(), InboxError> {
    let seen: Vec<String> = cached(deps)
        .map(|snapshot| inbox::repo_choices(&snapshot, &[], &[]))
        .unwrap_or_default()
        .into_iter()
        .map(|choice| choice.repo)
        .collect();
    let entry = match &change {
        RepoListChange::Add(text) => {
            let text = text.trim().trim_end_matches('/');
            let entry = remote_slug(text).unwrap_or_else(|| text.to_owned());
            // One well-formed entry, or nothing is changed.
            match normalize_filter(vec![entry]).pop() {
                Some(entry) => Some(entry),
                None => return Err(InboxError::BadRepository),
            }
        }
        _ => None,
    };
    settings::update(deps, |settings| {
        settings.repo_filter = match (&change, &entry) {
            (RepoListChange::Add(_), Some(entry)) => {
                settings.show_repo(entry, true);
                with_repo(&settings.repo_filter, &seen, entry)
            }
            (RepoListChange::Remove(repo), _) => {
                settings.show_repo(repo, true);
                without_repo(&settings.repo_filter, &seen, repo)
            }
            _ => Vec::new(),
        };
    })?;
    Ok(())
}

/// The classified inbox with whatever details are already loaded.
fn build(
    deps: &Deps,
    snapshot: &InboxSnapshot,
    hidden: &BTreeMap<String, HiddenMark>,
    runs: &[Run],
    settings: &Settings,
) -> Inbox {
    let options = InboxOptions {
        show_drafts: settings.show_drafts,
        show_approved_updates: settings.show_approved_updates,
        now: deps.clock.now(),
        stale_after_days: deps.config.stale_after_days,
    };
    let muted = &settings.muted_repos;
    let shown = inbox::without_repos(snapshot, muted);
    let mut inbox = inbox::classify(&shown, hidden, runs, options);
    let details = deps
        .details_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    inbox::enrich(
        &mut inbox,
        &shown,
        &details,
        &deps.config,
        &settings.severity_levels,
    );
    // The picker lists every repository, muted ones included.
    inbox.repos = inbox::repo_choices(snapshot, muted, &settings.repo_filter);
    inbox.repos_listed = !settings.repo_filter.is_empty();
    inbox::mark_local_clones(&mut inbox, &settings.clones);
    inbox
}

/// Loads files, commits and threads for pull requests that changed since the cache last read them.
/// A failure only leaves rows without their extras; the inbox itself is already known.
async fn load_details(deps: &Deps, snapshot: &InboxSnapshot) {
    // My own open pull requests too: their rows show what reviewers left open.
    let others: Vec<&InboxPr> = snapshot
        .reviewed
        .iter()
        .chain(&snapshot.requested)
        .chain(&snapshot.mine)
        .collect();
    let wanted: Vec<PrRef> = {
        let mut cache = deps
            .details_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        cache.retain(|id, _| others.iter().any(|pr| pr.id == *id));
        let mut wanted: Vec<PrRef> = Vec::new();
        for pr in &others {
            // A reply in a thread changes the pull request without moving its head.
            let current = cache
                .get(&pr.id)
                .is_some_and(|found| found.head_sha == pr.head_sha && found.as_of == pr.updated_at);
            if !current && !wanted.contains(&pr.pr) {
                wanted.push(pr.pr.clone());
            }
        }
        wanted
    };
    for batch in wanted.chunks(deps.config.details_batch.max(1)) {
        let Ok(loaded) = deps.git_host.pr_details(batch).await else {
            return;
        };
        let mut cache = deps
            .details_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for (pr, mut details) in loaded {
            if let Some(found) = others.iter().find(|other| other.pr == pr) {
                details.as_of = found.updated_at.clone();
                cache.insert(found.id.clone(), details);
            }
        }
    }
}

fn cached(deps: &Deps) -> Option<InboxSnapshot> {
    deps.inbox_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn load(deps: &Deps) -> Result<InboxDocument, StateError> {
    let Some(json) = deps.store.load(KEY)? else {
        return Ok(InboxDocument::default());
    };
    let mut document: InboxDocument =
        serde_json::from_str(&json).map_err(|_| StateError::Corrupt(KEY))?;
    if document.schema_version == WITHOUT_QUEUE {
        document.schema_version = SCHEMA_VERSION;
    }
    if document.schema_version != SCHEMA_VERSION {
        return Err(StateError::Corrupt(KEY));
    }
    Ok(document)
}

fn save(deps: &Deps, document: &InboxDocument) -> Result<(), StateError> {
    let json = serde_json::to_string(document).map_err(|_| StateError::Corrupt(KEY))?;
    Ok(deps.store.save(KEY, &json)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::inbox::tests::{pr, review};
    use crate::domain::inbox::{InboxList, ReviewState};
    use crate::domain::notify_diff::NotifyKind;
    use crate::domain::pr::Sha;
    use crate::fakes::{harness, Harness};
    use pollster::block_on;

    fn snapshot() -> InboxSnapshot {
        let mut updated = pr("updated", 4, "h2");
        updated.my_reviews = vec![review(
            "r1",
            ReviewState::ChangesRequested,
            false,
            Some("h1"),
        )];
        InboxSnapshot {
            viewer: "me".into(),
            requested: vec![pr("new", 1, "h1")],
            reviewed: vec![updated],
            mine: Vec::new(),
            closed_reviewed: Vec::new(),
            closed_mine: Vec::new(),
            not_shown: 0,
            sso_hidden_orgs: 0,
        }
    }

    fn sync(h: &Harness) -> Inbox {
        block_on(sync_inbox(&h.deps)).expect("synced").inbox
    }

    #[test]
    fn a_poll_notices_that_a_run_s_pull_request_moved_on() {
        use crate::app::list_runs::list_runs;
        use crate::app::start_review::{start_review, StartReviewInput};
        use crate::domain::compose::Drift;
        use crate::domain::review::Mode;
        use crate::fakes::{sample_pr, FETCHED_HEAD};

        let h = harness();
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
        };
        block_on(start_review(&h.deps, input)).expect("started");
        let mut reviewed = pr("run-pr", sample_pr().number, FETCHED_HEAD);
        reviewed.pr = sample_pr();
        let mut seen = snapshot();
        seen.requested.push(reviewed);
        h.git_host.set_inbox(seen.clone());
        let drift = || list_runs(&h.deps).expect("runs")[0].drift;

        assert!(!block_on(sync_inbox(&h.deps)).expect("synced").runs_changed);
        assert_eq!(drift(), Drift::Current);

        seen.requested[1].head_sha = Sha::new("pushed");
        h.git_host.set_inbox(seen);
        assert!(block_on(sync_inbox(&h.deps)).expect("synced").runs_changed);
        assert!(!drift().is_current());
        assert!(
            !block_on(sync_inbox(&h.deps)).expect("synced").runs_changed,
            "the same situation is not news twice"
        );
    }

    fn announced(h: &Harness) -> Vec<(NotifyKind, u32)> {
        let sent = h.notifier.sent.lock().expect("lock");
        sent.iter()
            .map(|event| (event.kind, event.pr.number))
            .collect()
    }

    #[test]
    fn the_first_poll_is_silent_and_later_ones_announce_only_news() {
        let h = harness();
        h.git_host.set_inbox(snapshot());
        let inbox = sync(&h);
        assert_eq!((inbox.items.len(), inbox.badge), (2, 2));
        assert!(announced(&h).is_empty(), "what already existed is not news");

        sync(&h);
        assert!(announced(&h).is_empty(), "nothing changed");

        let mut next = snapshot();
        next.requested.push(pr("another", 2, "h1"));
        next.reviewed[0].head_sha = Sha::new("h3");
        h.git_host.set_inbox(next.clone());
        sync(&h);
        assert_eq!(
            announced(&h),
            vec![
                (NotifyKind::ReviewRequested, 2),
                (NotifyKind::UpdatedAfterMyReview, 4)
            ]
        );

        h.git_host.set_inbox(next);
        sync(&h);
        assert_eq!(announced(&h).len(), 2, "each event is announced once");
    }

    #[test]
    fn the_review_queue_keeps_order_survives_polls_and_starts_nothing() {
        use crate::app::start_review::{start_review, StartReviewInput};
        use crate::domain::review::Mode;
        use crate::fakes::{sample_pr, FETCHED_HEAD};

        let h = harness();
        let mut third = pr("run-pr", sample_pr().number, FETCHED_HEAD);
        third.pr = sample_pr();
        let mut seen = snapshot();
        seen.requested.push(third);
        h.git_host.set_inbox(seen.clone());
        let plain = sync(&h);
        let place = |inbox: &Inbox, id: &str| {
            let found = inbox.items.iter().find(|item| item.id == id);
            found.and_then(|item| item.queued)
        };
        let next = |inbox: &Inbox| {
            inbox
                .queue_next
                .as_ref()
                .map(|next| (next.id.clone(), next.waiting))
        };

        assert_eq!(
            set_queued(&h.deps, "missing", true),
            Err(InboxError::UnknownPullRequest)
        );
        set_queued(&h.deps, "run-pr", true).expect("queued");
        set_queued(&h.deps, "updated", true).expect("queued");
        let queued = set_queued(&h.deps, "run-pr", true).expect("moved to the end");
        assert_eq!(
            (place(&queued, "updated"), place(&queued, "run-pr")),
            (Some(1), Some(2))
        );
        let polled = sync(&h);
        assert_eq!(next(&polled), Some(("updated".to_owned(), 2)));
        assert_eq!((polled.badge, polled.stats), (plain.badge, plain.stats));
        assert!(
            h.terminal.launches.lock().expect("lock").is_empty(),
            "a queue opens no terminal"
        );
        assert!(h.notifier.sent.lock().expect("lock").is_empty());

        // A run I started myself takes its pull request out; the other one leads.
        set_queued(&h.deps, "updated", false).expect("taken out");
        set_queued(&h.deps, "updated", true).expect("queued again");
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
        };
        block_on(start_review(&h.deps, input)).expect("started");
        let current = current_inbox(&h.deps).expect("cached").expect("inbox");
        assert_eq!(next(&current), Some(("updated".to_owned(), 1)));
        let stored = h.deps.store.load(KEY).expect("read").expect("document");
        assert!(
            stored.contains(r#""queue":["updated"]"#),
            "gone at once: {stored}"
        );
        assert_eq!(
            set_queued(&h.deps, "run-pr", true),
            Err(InboxError::UnknownPullRequest)
        );

        // A pull request that left the poll leaves the queue for good.
        seen.reviewed.clear();
        h.git_host.set_inbox(seen);
        assert_eq!(next(&sync(&h)), None);
        let stored = h.deps.store.load(KEY).expect("read").expect("document");
        assert!(stored.contains(r#""queue":[]"#), "{stored}");
    }

    #[test]
    fn a_document_from_before_the_queue_keeps_its_marks() {
        let h = harness();
        let old = r#"{"schemaVersion":1,"seeded":true,"notified":["e1"],"hidden":{}}"#;
        h.deps.store.save(KEY, old).expect("saved");
        let document = load(&h.deps).expect("read");
        assert_eq!(document.schema_version, SCHEMA_VERSION);
        assert!(document.seeded && document.queue.is_empty());
        assert_eq!(document.notified, vec!["e1".to_owned()]);
        let newer = r#"{"schemaVersion":3,"seeded":true,"notified":[],"hidden":{}}"#;
        h.deps.store.save(KEY, newer).expect("saved");
        assert!(load(&h.deps).is_err());
    }

    #[test]
    fn a_muted_repository_is_not_shown_counted_or_announced() {
        let h = harness();
        let mut seen = snapshot();
        let mut elsewhere = pr("elsewhere", 90, "h1");
        elsewhere.pr.repo = "api".into();
        seen.requested.push(elsewhere);
        h.git_host.set_inbox(seen.clone());
        assert_eq!(sync(&h).badge, 3);

        let muted = set_repo_shown(&h.deps, "acme/api", false).expect("muted");
        assert_eq!((muted.items.len(), muted.badge), (2, 2));
        assert_eq!(muted.repos.len(), 2, "the muted one stays in the picker");
        assert!(muted
            .repos
            .iter()
            .any(|repo| repo.repo == "acme/api" && !repo.shown && repo.count == 1));

        // News in the muted repository stays silent, also after it is shown again.
        let mut another = pr("another", 91, "h1");
        another.pr.repo = "api".into();
        seen.requested.push(another);
        seen.requested.push(pr("loud", 2, "h1"));
        h.git_host.set_inbox(seen.clone());
        assert_eq!(sync(&h).badge, 3);
        assert_eq!(announced(&h), vec![(NotifyKind::ReviewRequested, 2)]);

        let back = set_repo_shown(&h.deps, "acme/api", true).expect("shown");
        assert_eq!(back.badge, 5);
        sync(&h);
        assert_eq!(announced(&h).len(), 1, "old events are not replayed");
    }

    #[test]
    fn the_repository_list_is_edited_from_what_is_visible() {
        let h = harness();
        let mut seen = snapshot();
        let mut elsewhere = pr("elsewhere", 90, "h1");
        elsewhere.pr.repo = "api".into();
        seen.requested.push(elsewhere);
        h.git_host.set_inbox(seen);
        assert!(!sync(&h).repos_listed);
        let list = || settings::load(&h.deps).expect("settings").repo_filter;

        let add = |text: &str| change_repo_list(&h.deps, RepoListChange::Add(text.into()));
        assert_eq!(add("not a repo!"), Err(InboxError::BadRepository));
        assert!(list().is_empty());

        add(" https://github.com/octo/cat/ ").expect("added");
        assert_eq!(list(), vec!["acme/api", "acme/web", "octo/cat"]);
        let inbox = current_inbox(&h.deps).expect("inbox").expect("cached");
        assert!(inbox.repos_listed);
        assert!(inbox
            .repos
            .iter()
            .any(|repo| repo.repo == "octo/cat" && repo.count == 0));

        change_repo_list(&h.deps, RepoListChange::Remove("acme/api".into())).expect("removed");
        assert_eq!(list(), vec!["acme/web", "octo/cat"]);
        change_repo_list(&h.deps, RepoListChange::Clear).expect("cleared");
        assert!(list().is_empty());
    }

    #[test]
    fn hiding_lasts_until_the_pull_request_changes() {
        let h = harness();
        assert_eq!(
            set_hidden(&h.deps, "new", true),
            Err(InboxError::UnknownPullRequest),
            "no poll yet"
        );
        assert_eq!(current_inbox(&h.deps), Ok(None));
        h.git_host.set_inbox(snapshot());
        sync(&h);

        let inbox = set_hidden(&h.deps, "new", true).expect("hidden");
        assert_eq!(inbox.badge, 1);
        assert!(inbox
            .items
            .iter()
            .any(|item| item.id == "new" && item.hidden));
        assert_eq!(sync(&h).badge, 1, "still hidden after a poll");
        assert_eq!(
            set_hidden(&h.deps, "missing", true),
            Err(InboxError::UnknownPullRequest)
        );

        let mut pushed = snapshot();
        pushed.requested[0].head_sha = Sha::new("h9");
        h.git_host.set_inbox(pushed);
        let inbox = sync(&h);
        assert_eq!(inbox.badge, 2, "a new commit brings it back");
        assert!(inbox.items.iter().all(|item| !item.hidden));

        set_hidden(&h.deps, "new", true).expect("hidden again");
        assert_eq!(set_hidden(&h.deps, "new", false).expect("shown").badge, 2);
    }

    #[test]
    fn the_host_is_asked_for_what_closed_in_the_last_days() {
        let h = harness();
        h.git_host.set_inbox(snapshot());
        sync(&h);
        let scopes = h.git_host.inbox_scopes.lock().expect("lock");
        assert_eq!(scopes.len(), 1);
        assert_eq!(
            scopes[0].closed_since, "2027-01-01",
            "two weeks before the clock"
        );
    }

    #[test]
    fn settings_shape_the_inbox_and_host_errors_pass_through() {
        let h = harness();
        let mut with_draft = snapshot();
        let mut draft = pr("draft", 3, "h1");
        draft.is_draft = true;
        with_draft.requested.push(draft);
        h.git_host.set_inbox(with_draft);
        let quiet = sync(&h);
        let draft = quiet.items.iter().find(|item| item.id == "draft");
        assert_eq!(
            draft.map(|item| item.list),
            Some(None),
            "only in the overview"
        );
        assert_eq!(
            quiet
                .items
                .iter()
                .filter(|item| item.list.is_some())
                .count(),
            2
        );

        settings::update(&h.deps, |settings| settings.show_drafts = true).expect("saved");
        let inbox = sync(&h);
        assert!(inbox
            .items
            .iter()
            .any(|item| item.id == "draft" && item.list == Some(InboxList::NeedsMyReview)));

        h.git_host.fail_at.set("inbox");
        assert!(matches!(
            block_on(sync_inbox(&h.deps)),
            Err(InboxError::GitHost(_))
        ));
        assert!(
            current_inbox(&h.deps).expect("cached").is_some(),
            "the last inbox stays available"
        );
    }

    #[test]
    fn details_are_loaded_once_per_head() {
        use crate::domain::inbox::{ChangedFile, CommitsAfter, PrDetails};
        let h = harness();
        h.git_host.set_inbox(snapshot());
        let details = |head: &str, commits: &[&str]| PrDetails {
            head_sha: Sha::new(head),
            files: vec![ChangedFile {
                path: "src/a.ts".into(),
                additions: 5,
                deletions: 1,
            }],
            more_files: false,
            commits: commits.iter().map(|sha| Sha::new(*sha)).collect(),
            all_commits: true,
            commit_lines: Vec::new(),
            threads: Vec::new(),
            as_of: String::new(),
        };
        h.git_host
            .details
            .lock()
            .expect("lock")
            .insert(4, details("h2", &["h1", "h2"]));
        h.git_host
            .details
            .lock()
            .expect("lock")
            .insert(1, details("h1", &["h1"]));

        let inbox = sync(&h);
        let updated = inbox
            .items
            .iter()
            .find(|item| item.id == "updated")
            .expect("item");
        assert_eq!(updated.commits_after, Some(CommitsAfter::Exactly(1)));
        assert!(updated.smart_diff.is_some());
        sync(&h);
        assert_eq!(
            h.git_host.details_requests.lock().expect("lock").len(),
            1,
            "unchanged heads are not asked again"
        );

        // A reply changes the pull request but not its head: it is read again, alone.
        let mut answered = snapshot();
        answered.reviewed[0].updated_at = "2026-11-10T11:00:00Z".into();
        h.git_host.set_inbox(answered);
        sync(&h);
        assert_eq!(
            h.git_host.details_requests.lock().expect("lock").last(),
            Some(&vec![4])
        );
        assert_eq!(h.git_host.details_requests.lock().expect("lock").len(), 2);

        // A push moves one head: only that pull request is asked for again.
        let mut pushed = snapshot();
        pushed.reviewed[0].head_sha = Sha::new("h3");
        h.git_host.set_inbox(pushed);
        h.git_host
            .details
            .lock()
            .expect("lock")
            .insert(4, details("h3", &["h1", "h2", "h3"]));
        let inbox = sync(&h);
        assert_eq!(
            h.git_host.details_requests.lock().expect("lock").last(),
            Some(&vec![4])
        );
        let updated = inbox
            .items
            .iter()
            .find(|item| item.id == "updated")
            .expect("item");
        assert_eq!(updated.commits_after, Some(CommitsAfter::Exactly(2)));
        assert_eq!(
            current_inbox(&h.deps)
                .expect("cached")
                .expect("inbox")
                .items,
            inbox.items
        );
    }

    #[test]
    fn a_failed_details_request_leaves_the_inbox_usable() {
        let h = harness();
        h.git_host.set_inbox(snapshot());
        h.git_host.fail_at.set("details");
        let inbox = sync(&h);
        assert_eq!(inbox.badge, 2);
        assert!(inbox
            .items
            .iter()
            .all(|item| item.smart_diff.is_none() && item.commits_after.is_none()));
    }
}
