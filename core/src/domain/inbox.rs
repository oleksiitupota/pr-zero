//! Sorts the pull requests that involve the viewer into the lists of the inbox.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::config::Config;
use super::pr::{PrRef, RunId, Sha};
use super::run::Run;
use super::smart_diff::{self, FileChange, SmartDiffSummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ReviewState {
    Approved,
    ChangesRequested,
    Commented,
    Dismissed,
    Pending,
}

/// One review as the host reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRecord {
    pub id: String,
    pub author: String,
    pub state: ReviewState,
    pub has_body: bool,
    /// Missing when the commit was dropped by a force-push.
    pub commit: Option<Sha>,
    pub submitted_at: Option<String>,
}

/// A pull request as one of the inbox searches returned it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxPr {
    /// The host's stable id; one pull request can show up in several searches.
    pub id: String,
    pub pr: PrRef,
    pub title: String,
    pub url: String,
    pub author: String,
    pub is_draft: bool,
    pub head_sha: Sha,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub updated_at: String,
    /// The host's overall decision; empty in repositories without required reviews.
    pub decision: Option<ReviewState>,
    /// The latest approving or blocking review of each reviewer.
    pub opinions: Vec<ReviewState>,
    /// The viewer's own reviews (other people's pull requests), oldest first.
    pub my_reviews: Vec<ReviewRecord>,
    /// The latest reviews by anyone (the viewer's pull requests), oldest first.
    pub recent_reviews: Vec<ReviewRecord>,
    /// Whether the viewer's own pull request can be merged as it is; asked only for those.
    pub health: PrHealth,
}

/// The combined result of the checks on the head commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ChecksState {
    Passing,
    Failing,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PrHealth {
    /// None when the repository runs no checks, or for someone else's pull request.
    pub checks: Option<ChecksState>,
    /// The branch conflicts with its base and cannot be merged until that is resolved.
    pub conflicts: bool,
}

/// What the three searches returned, before any decision is made.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InboxSnapshot {
    pub viewer: String,
    pub requested: Vec<InboxPr>,
    pub reviewed: Vec<InboxPr>,
    pub mine: Vec<InboxPr>,
    /// Results the host has beyond what one page returned, summed over the searches.
    pub not_shown: u32,
    /// Organizations whose pull requests the host left out for lack of single sign-on authorization.
    pub sso_hidden_orgs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum InboxList {
    NeedsMyReview,
    UpdatedAfterMyReview,
    ChangesRequested,
    ReadyToMerge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum MyReviewStatus {
    NotReviewed,
    /// My review covers the current head.
    Reviewed {
        state: ReviewState,
        at: Option<String>,
    },
    /// Commits were added, or history was rewritten, after my review.
    ReviewedThenUpdated {
        state: ReviewState,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub id: String,
    pub list: InboxList,
    pub pr: PrRef,
    pub title: String,
    pub url: String,
    pub author: String,
    pub is_draft: bool,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub updated_at: String,
    /// Review was requested again after I had already reviewed.
    pub re_requested: bool,
    pub my_review: MyReviewStatus,
    /// A run of the agent that is in progress or waiting for me.
    pub agent_run: Option<RunId>,
    pub hidden: bool,
    /// Someone else's pull request: it can be reviewed, and hidden until it changes.
    pub reviewable: bool,
    /// How much was pushed after my review; known once the details are loaded.
    pub commits_after: Option<CommitsAfter>,
    /// File classes of the change; known once the details are loaded.
    pub smart_diff: Option<SmartDiffSummary>,
    /// Checks and conflicts of my own pull request; empty for the others.
    pub health: PrHealth,
    /// A local clone of the repository is known, so its code can be opened in the editor.
    pub local_clone: bool,
}

/// Files and recent commits of one pull request, loaded apart from the inbox itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrDetails {
    /// The head these details describe; details of an older head are not used.
    pub head_sha: Sha,
    pub files: Vec<ChangedFile>,
    /// The pull request has more files than were loaded.
    pub more_files: bool,
    /// The latest commits, oldest first.
    pub commits: Vec<Sha>,
    /// The list holds every commit of the pull request, not just the latest ones.
    pub all_commits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind", content = "count")]
pub enum CommitsAfter {
    /// Exactly this many commits came after the reviewed one.
    Exactly(u32),
    /// At least this many: the reviewed commit is older than the loaded ones.
    AtLeast(u32),
    /// The reviewed commit is no longer part of the pull request.
    Rewritten,
}

pub fn commits_after(details: &PrDetails, reviewed: Option<&Sha>) -> CommitsAfter {
    let position = reviewed.and_then(|sha| details.commits.iter().position(|commit| commit == sha));
    let count = |commits: usize| u32::try_from(commits).unwrap_or(u32::MAX);
    match position {
        Some(index) => CommitsAfter::Exactly(count(details.commits.len() - 1 - index)),
        None if reviewed.is_some() && !details.all_commits => {
            CommitsAfter::AtLeast(count(details.commits.len()))
        }
        None => CommitsAfter::Rewritten,
    }
}

/// Adds what the details tell to the items they belong to; other items stay as they are.
pub fn enrich(
    inbox: &mut Inbox,
    snapshot: &InboxSnapshot,
    details: &BTreeMap<String, PrDetails>,
    config: &Config,
) {
    for item in inbox.items.iter_mut().filter(|item| item.reviewable) {
        // The review search carries my reviews, so its copy is looked up first.
        let pr = snapshot
            .reviewed
            .iter()
            .chain(&snapshot.requested)
            .find(|pr| pr.id == item.id);
        let (Some(pr), Some(found)) = (pr, details.get(&item.id)) else {
            continue;
        };
        if found.head_sha != pr.head_sha {
            continue;
        }
        let changes: Vec<FileChange<'_>> = found
            .files
            .iter()
            .map(|file| FileChange {
                path: &file.path,
                additions: file.additions,
                deletions: file.deletions,
            })
            .collect();
        let mut summary = smart_diff::summarize(&changes, config);
        summary.large |= found.more_files;
        item.smart_diff = Some(summary);
        if matches!(item.my_review, MyReviewStatus::ReviewedThenUpdated { .. }) {
            let reviewed =
                significant_review(&pr.my_reviews).and_then(|review| review.commit.as_ref());
            item.commits_after = Some(commits_after(found, reviewed));
        }
    }
}

/// What made the user hide a pull request; it comes back when any of this changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenMark {
    pub head_sha: Sha,
    pub requested: bool,
    pub last_my_review_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Inbox {
    pub viewer: String,
    pub items: Vec<InboxItem>,
    /// Unique pull requests waiting for my review or updated after it, without hidden ones.
    pub badge: u32,
    pub not_shown: u32,
    /// Organizations whose pull requests are missing until the token is authorized for them.
    pub sso_hidden_orgs: u32,
    /// Every repository the poll saw, for choosing which ones to look at now.
    pub repos: Vec<RepoChoice>,
    /// A list of repositories is in force; otherwise everything the host returns is shown.
    pub repos_listed: bool,
}

/// Marks the rows whose repository has a local clone, given as "owner/repo" keys.
pub fn mark_local_clones(inbox: &mut Inbox, clones: &BTreeMap<String, String>) {
    for item in &mut inbox.items {
        item.local_clone = clones.contains_key(&item.pr.slug());
    }
}

/// One repository in the picker above the lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RepoChoice {
    /// "owner/repo".
    pub repo: String,
    /// Open pull requests of mine or for me in it.
    pub count: u32,
    pub shown: bool,
}

/// The repositories of a poll with their pull request counts; muted and listed ones stay even when empty.
pub fn repo_choices(
    snapshot: &InboxSnapshot,
    muted: &[String],
    listed: &[String],
) -> Vec<RepoChoice> {
    let mut ids: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    // An owner entry names no repository by itself; its repositories show up once they have pull requests.
    for repo in muted
        .iter()
        .chain(listed)
        .filter(|entry| entry.contains('/'))
    {
        ids.entry(repo.clone()).or_default();
    }
    let all = snapshot
        .requested
        .iter()
        .chain(&snapshot.reviewed)
        .chain(&snapshot.mine);
    for pr in all {
        ids.entry(pr.pr.slug()).or_default().insert(&pr.id);
    }
    ids.into_iter()
        .map(|(repo, prs)| RepoChoice {
            shown: !muted.contains(&repo),
            count: u32::try_from(prs.len()).unwrap_or(u32::MAX),
            repo,
        })
        .collect()
}

/// The poll without the pull requests of muted repositories.
pub fn without_repos(snapshot: &InboxSnapshot, muted: &[String]) -> InboxSnapshot {
    let keep = |prs: &[InboxPr]| -> Vec<InboxPr> {
        prs.iter()
            .filter(|pr| !muted.contains(&pr.pr.slug()))
            .cloned()
            .collect()
    };
    InboxSnapshot {
        viewer: snapshot.viewer.clone(),
        requested: keep(&snapshot.requested),
        reviewed: keep(&snapshot.reviewed),
        mine: keep(&snapshot.mine),
        not_shown: snapshot.not_shown,
        sso_hidden_orgs: snapshot.sso_hidden_orgs,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxOptions {
    pub show_drafts: bool,
    /// Also list pull requests that changed after I approved them.
    pub show_approved_updates: bool,
}

/// My last review that carries an opinion or a text; bare thread replies do not count.
pub fn significant_review(reviews: &[ReviewRecord]) -> Option<&ReviewRecord> {
    reviews.iter().rev().find(|review| match review.state {
        ReviewState::Approved | ReviewState::ChangesRequested => true,
        ReviewState::Commented => review.has_body,
        ReviewState::Dismissed | ReviewState::Pending => false,
    })
}

pub fn my_review_status(pr: &InboxPr) -> MyReviewStatus {
    match significant_review(&pr.my_reviews) {
        None => MyReviewStatus::NotReviewed,
        Some(review) if review.commit.as_ref() == Some(&pr.head_sha) => MyReviewStatus::Reviewed {
            state: review.state,
            at: review.submitted_at.clone(),
        },
        Some(review) => MyReviewStatus::ReviewedThenUpdated {
            state: review.state,
        },
    }
}

pub fn hidden_mark(pr: &InboxPr, requested: bool) -> HiddenMark {
    HiddenMark {
        head_sha: pr.head_sha.clone(),
        requested,
        last_my_review_id: significant_review(&pr.my_reviews).map(|review| review.id.clone()),
    }
}

/// Where one of my own pull requests belongs, if anywhere.
fn own_list(pr: &InboxPr) -> Option<InboxList> {
    let decided = pr.decision.or_else(|| {
        // Without required reviews the host leaves the decision empty: derive it from opinions.
        if pr.opinions.contains(&ReviewState::ChangesRequested) {
            Some(ReviewState::ChangesRequested)
        } else if pr.opinions.contains(&ReviewState::Approved) {
            Some(ReviewState::Approved)
        } else {
            None
        }
    });
    match decided {
        Some(ReviewState::ChangesRequested) => Some(InboxList::ChangesRequested),
        Some(ReviewState::Approved) => Some(InboxList::ReadyToMerge),
        _ => None,
    }
}

/// Counted by the badge: someone waits for my review, and I have not put it aside.
fn waits_for_me(item: &InboxItem) -> bool {
    !item.hidden
        && matches!(
            item.list,
            InboxList::NeedsMyReview | InboxList::UpdatedAfterMyReview
        )
}

/// How many pull requests wait for me, by the reason they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waiting {
    pub requested: u32,
    pub updated: u32,
}

pub fn waiting(inbox: &Inbox) -> Waiting {
    let count = |list: InboxList| {
        let items = inbox
            .items
            .iter()
            .filter(|item| item.list == list && waits_for_me(item));
        u32::try_from(items.count()).unwrap_or(u32::MAX)
    };
    Waiting {
        requested: count(InboxList::NeedsMyReview),
        updated: count(InboxList::UpdatedAfterMyReview),
    }
}

/// A pull request as one line of the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub pr: PrRef,
    pub label: String,
}

/// The first pull requests the badge counts: the pinned one, new requests, then updated ones.
pub fn menu_entries(inbox: &Inbox, pinned: Option<&PrRef>, config: &Config) -> Vec<MenuEntry> {
    let is_pinned = |item: &InboxItem| Some(&item.pr) == pinned;
    let of = |list: Option<InboxList>| {
        inbox.items.iter().filter(move |item| match list {
            Some(list) => item.list == list && waits_for_me(item) && !is_pinned(item),
            None => is_pinned(item),
        })
    };
    of(None)
        .take(1)
        .chain(of(Some(InboxList::NeedsMyReview)))
        .chain(of(Some(InboxList::UpdatedAfterMyReview)))
        .take(config.tray_menu_prs)
        .map(|item| {
            let full = format!("{} #{} — {}", item.pr.repo, item.pr.number, item.title);
            let mut label: String = full.chars().take(config.tray_label_chars).collect();
            if label.len() < full.len() {
                label.push('…');
            }
            MenuEntry {
                pr: item.pr.clone(),
                label,
            }
        })
        .collect()
}

pub fn classify(
    snapshot: &InboxSnapshot,
    hidden: &BTreeMap<String, HiddenMark>,
    runs: &[Run],
    options: InboxOptions,
) -> Inbox {
    let requested_ids: BTreeSet<&str> =
        snapshot.requested.iter().map(|pr| pr.id.as_str()).collect();
    let mut seen = BTreeSet::new();
    let mut items = Vec::new();
    let mut push = |pr: &InboxPr, list: InboxList, requested: bool| {
        if !seen.insert(pr.id.clone())
            || (pr.is_draft && !options.show_drafts && list == InboxList::NeedsMyReview)
        {
            return;
        }
        let my_review = my_review_status(pr);
        items.push(InboxItem {
            id: pr.id.clone(),
            list,
            pr: pr.pr.clone(),
            title: pr.title.clone(),
            url: pr.url.clone(),
            author: pr.author.clone(),
            is_draft: pr.is_draft,
            additions: pr.additions,
            deletions: pr.deletions,
            changed_files: pr.changed_files,
            updated_at: pr.updated_at.clone(),
            re_requested: requested && my_review != MyReviewStatus::NotReviewed,
            my_review,
            agent_run: runs
                .iter()
                .find(|run| run.pr == pr.pr && run.status.is_active())
                .map(|run| run.id.clone()),
            hidden: hidden.get(&pr.id) == Some(&hidden_mark(pr, requested)),
            reviewable: matches!(
                list,
                InboxList::NeedsMyReview | InboxList::UpdatedAfterMyReview
            ),
            commits_after: None,
            smart_diff: None,
            health: pr.health,
            local_clone: false,
        });
    };

    // The review search knows my reviews; use its copy of a pull request when both have it.
    for pr in &snapshot.requested {
        let richer = snapshot
            .reviewed
            .iter()
            .find(|other| other.id == pr.id)
            .unwrap_or(pr);
        push(richer, InboxList::NeedsMyReview, true);
    }
    for pr in &snapshot.reviewed {
        // My approval still stands after new commits: the author needs nothing from me unless they ask.
        let updated = match my_review_status(pr) {
            MyReviewStatus::ReviewedThenUpdated { state } => {
                state != ReviewState::Approved || options.show_approved_updates
            }
            _ => false,
        };
        if updated && !requested_ids.contains(pr.id.as_str()) {
            push(pr, InboxList::UpdatedAfterMyReview, false);
        }
    }
    for pr in &snapshot.mine {
        if let Some(list) = own_list(pr) {
            push(pr, list, false);
        }
    }

    let badge = items.iter().filter(|item| waits_for_me(item)).count();
    Inbox {
        viewer: snapshot.viewer.clone(),
        items,
        badge: u32::try_from(badge).unwrap_or(u32::MAX),
        not_shown: snapshot.not_shown,
        sso_hidden_orgs: snapshot.sso_hidden_orgs,
        repos: repo_choices(snapshot, &[], &[]),
        repos_listed: false,
    }
}

/// Marks that no longer describe their pull request are dropped, so it shows up again.
pub fn prune_hidden(hidden: &mut BTreeMap<String, HiddenMark>, snapshot: &InboxSnapshot) {
    let requested: BTreeSet<&str> = snapshot.requested.iter().map(|pr| pr.id.as_str()).collect();
    let current: BTreeMap<&str, HiddenMark> = snapshot
        .reviewed
        .iter()
        .chain(&snapshot.requested)
        .map(|pr| {
            (
                pr.id.as_str(),
                hidden_mark(pr, requested.contains(pr.id.as_str())),
            )
        })
        .fold(BTreeMap::new(), |mut marks, (id, mark)| {
            // The review search comes first and knows my reviews; keep its mark.
            marks.entry(id).or_insert(mark);
            marks
        });
    hidden.retain(|id, mark| current.get(id.as_str()) == Some(mark));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::domain::review::Mode;
    use crate::domain::run_state::RunStatus;

    pub(crate) fn pr(id: &str, number: u32, head: &str) -> InboxPr {
        InboxPr {
            id: id.into(),
            pr: PrRef {
                owner: "acme".into(),
                repo: "web".into(),
                number,
            },
            title: format!("PR {number}"),
            url: format!("https://github.com/acme/web/pull/{number}"),
            author: "alice".into(),
            is_draft: false,
            head_sha: Sha::new(head),
            additions: 10,
            deletions: 2,
            changed_files: 3,
            updated_at: "2026-11-10T10:00:00Z".into(),
            decision: None,
            opinions: Vec::new(),
            my_reviews: Vec::new(),
            recent_reviews: Vec::new(),
            health: PrHealth::default(),
        }
    }

    pub(crate) fn review(
        id: &str,
        state: ReviewState,
        has_body: bool,
        commit: Option<&str>,
    ) -> ReviewRecord {
        ReviewRecord {
            id: id.into(),
            author: "me".into(),
            state,
            has_body,
            commit: commit.map(Sha::new),
            submitted_at: Some("2026-11-09T09:00:00Z".into()),
        }
    }

    fn with_reviews(mut pr: InboxPr, reviews: Vec<ReviewRecord>) -> InboxPr {
        pr.my_reviews = reviews;
        pr
    }

    const OPTIONS: InboxOptions = InboxOptions {
        show_drafts: false,
        show_approved_updates: true,
    };

    fn lists(inbox: &Inbox) -> Vec<(&str, InboxList)> {
        inbox
            .items
            .iter()
            .map(|item| (item.id.as_str(), item.list))
            .collect()
    }

    #[test]
    fn picks_the_last_review_that_says_something() {
        use ReviewState::{Approved, ChangesRequested, Commented, Dismissed};
        let cases: [(Vec<ReviewRecord>, Option<&str>); 5] = [
            (vec![], None),
            (vec![review("r1", Commented, false, Some("a"))], None),
            (
                vec![
                    review("r1", Approved, false, Some("a")),
                    review("r2", Commented, false, Some("b")),
                ],
                Some("r1"),
            ),
            (
                vec![
                    review("r1", ChangesRequested, true, Some("a")),
                    review("r2", Commented, true, Some("b")),
                ],
                Some("r2"),
            ),
            (vec![review("r1", Dismissed, true, Some("a"))], None),
        ];
        for (reviews, expected) in cases {
            assert_eq!(
                significant_review(&reviews).map(|r| r.id.as_str()),
                expected,
                "{reviews:?}"
            );
        }
    }

    #[test]
    fn my_review_status_compares_with_the_head() {
        use ReviewState::{Approved, ChangesRequested};
        let fresh = pr("a", 1, "h1");
        assert_eq!(my_review_status(&fresh), MyReviewStatus::NotReviewed);

        let current = with_reviews(
            pr("a", 1, "h1"),
            vec![review("r1", Approved, false, Some("h1"))],
        );
        assert!(matches!(
            my_review_status(&current),
            MyReviewStatus::Reviewed {
                state: Approved,
                ..
            }
        ));

        let moved = with_reviews(
            pr("a", 1, "h2"),
            vec![review("r1", ChangesRequested, true, Some("h1"))],
        );
        assert_eq!(
            my_review_status(&moved),
            MyReviewStatus::ReviewedThenUpdated {
                state: ChangesRequested
            }
        );

        let rewritten = with_reviews(pr("a", 1, "h2"), vec![review("r1", Approved, false, None)]);
        assert_eq!(
            my_review_status(&rewritten),
            MyReviewStatus::ReviewedThenUpdated { state: Approved }
        );
    }

    fn snapshot() -> InboxSnapshot {
        use ReviewState::{Approved, ChangesRequested, Commented};
        let re_requested = with_reviews(
            pr("rr", 2, "h2"),
            vec![review("r9", ChangesRequested, true, Some("h1"))],
        );
        let mut draft = pr("draft", 3, "h1");
        draft.is_draft = true;
        let mut approved_mine = pr("mine-ok", 10, "h1");
        approved_mine.decision = Some(Approved);
        let mut blocked_mine = pr("mine-blocked", 11, "h1");
        blocked_mine.opinions = vec![Approved, ChangesRequested];
        let mut optional_ok = pr("mine-optional", 12, "h1");
        optional_ok.opinions = vec![Approved];
        InboxSnapshot {
            viewer: "me".into(),
            requested: vec![pr("new", 1, "h1"), pr("rr", 2, "h2"), draft],
            reviewed: vec![
                re_requested,
                with_reviews(
                    pr("updated", 4, "h2"),
                    vec![review("r1", Approved, false, Some("h1"))],
                ),
                with_reviews(
                    pr("current", 5, "h1"),
                    vec![review("r2", Approved, false, Some("h1"))],
                ),
                with_reviews(
                    pr("replies-only", 6, "h2"),
                    vec![review("r3", Commented, false, Some("h1"))],
                ),
            ],
            mine: vec![
                approved_mine,
                blocked_mine,
                optional_ok,
                pr("mine-waiting", 13, "h1"),
            ],
            not_shown: 7,
            sso_hidden_orgs: 0,
        }
    }

    #[test]
    fn marks_rows_whose_repository_has_a_clone() {
        let mut inbox = classify(&snapshot(), &BTreeMap::new(), &[], OPTIONS);
        let slug = inbox.items[0].pr.slug();
        let clones = BTreeMap::from([(slug.clone(), "/code/web".to_owned())]);
        mark_local_clones(&mut inbox, &clones);
        assert!(!inbox.items.is_empty());
        for item in &inbox.items {
            assert_eq!(item.local_clone, item.pr.slug() == slug, "{}", item.id);
        }
        mark_local_clones(&mut inbox, &BTreeMap::new());
        assert!(inbox.items.iter().all(|item| !item.local_clone));
    }

    #[test]
    fn sorts_pull_requests_into_lists() {
        let inbox = classify(&snapshot(), &BTreeMap::new(), &[], OPTIONS);
        assert_eq!(
            lists(&inbox),
            vec![
                ("new", InboxList::NeedsMyReview),
                ("rr", InboxList::NeedsMyReview),
                ("updated", InboxList::UpdatedAfterMyReview),
                ("mine-ok", InboxList::ReadyToMerge),
                ("mine-blocked", InboxList::ChangesRequested),
                ("mine-optional", InboxList::ReadyToMerge),
            ]
        );
        let flags: Vec<_> = inbox
            .items
            .iter()
            .take(2)
            .map(|item| item.re_requested)
            .collect();
        assert_eq!(flags, vec![false, true]);
        assert!(matches!(
            inbox.items[1].my_review,
            MyReviewStatus::ReviewedThenUpdated { .. }
        ));
        assert_eq!((inbox.badge, inbox.not_shown), (3, 7));
        let reviewable: Vec<_> = inbox.items.iter().map(|item| item.reviewable).collect();
        assert_eq!(reviewable, vec![true, true, true, false, false, false]);
        assert_eq!(inbox.viewer, "me");
    }

    #[test]
    fn drafts_show_only_on_request() {
        let inbox = classify(
            &snapshot(),
            &BTreeMap::new(),
            &[],
            InboxOptions {
                show_drafts: true,
                ..OPTIONS
            },
        );
        assert!(inbox
            .items
            .iter()
            .any(|item| item.id == "draft" && item.is_draft));
        assert_eq!(inbox.badge, 4);
    }

    #[test]
    fn marks_pull_requests_that_have_an_agent_run() {
        let run = Run {
            id: RunId::new("run00001"),
            pr: PrRef {
                owner: "acme".into(),
                repo: "web".into(),
                number: 4,
            },
            title: String::new(),
            head_sha: Sha::new("h2"),
            merge_base: None,
            mode: Mode::Standard,
            role_ids: Vec::new(),
            status: RunStatus::Ready,
            started_at: crate::domain::pr::Timestamp(0),
            error: None,
            own_pr: false,
            compose: Default::default(),
            posted_url: None,
            model: None,
            effort: Default::default(),
            preset: None,
            severity_levels: Default::default(),
        };
        let mut posted = run.clone();
        posted.pr.number = 1;
        posted.status = RunStatus::Posted;
        let inbox = classify(&snapshot(), &BTreeMap::new(), &[run, posted], OPTIONS);
        let with_run: Vec<_> = inbox
            .items
            .iter()
            .filter(|item| item.agent_run.is_some())
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(
            with_run,
            vec!["updated"],
            "a finished run is not a draft any more"
        );
    }

    #[test]
    fn muted_repositories_leave_the_poll_but_stay_in_the_picker() {
        let mut snapshot = snapshot();
        let mut elsewhere = pr("elsewhere", 90, "h1");
        elsewhere.pr.repo = "api".into();
        snapshot.requested.push(elsewhere);
        let total = |snapshot: &InboxSnapshot| {
            snapshot.requested.len() + snapshot.reviewed.len() + snapshot.mine.len()
        };
        let muted = vec!["acme/api".to_owned(), "acme/gone".to_owned()];

        let listed = vec!["acme".to_owned(), "octo/quiet".to_owned()];
        let with_listed = repo_choices(&snapshot, &[], &listed);
        let names: Vec<_> = with_listed
            .iter()
            .map(|choice| choice.repo.as_str())
            .collect();
        assert_eq!(names, vec!["acme/api", "acme/web", "octo/quiet"]);
        assert_eq!(with_listed[2].count, 0);

        let choices = repo_choices(&snapshot, &muted, &[]);
        let view: Vec<_> = choices
            .iter()
            .map(|choice| (choice.repo.as_str(), choice.count > 0, choice.shown))
            .collect();
        assert_eq!(
            view,
            vec![
                ("acme/api", true, false),
                ("acme/gone", false, false),
                ("acme/web", true, true)
            ]
        );
        assert_eq!(choices[0].count, 1);

        let left = without_repos(&snapshot, &muted);
        assert_eq!(total(&left), total(&snapshot) - 1);
        assert!(left.requested.iter().all(|pr| pr.pr.repo == "web"));
        assert_eq!(without_repos(&snapshot, &[]), snapshot);
    }

    #[test]
    fn a_pull_request_i_approved_does_not_come_back_on_new_commits_unless_asked() {
        let reviewed = |id: &str, number, state| {
            let mut pr = pr(id, number, "h2");
            pr.my_reviews = vec![review("r", state, true, Some("h1"))];
            pr
        };
        let approved = reviewed("approved", 1, ReviewState::Approved);
        let mut snapshot = InboxSnapshot {
            viewer: "me".into(),
            requested: Vec::new(),
            reviewed: vec![
                approved.clone(),
                reviewed("blocked", 2, ReviewState::ChangesRequested),
                reviewed("commented", 3, ReviewState::Commented),
            ],
            mine: Vec::new(),
            not_shown: 0,
            sso_hidden_orgs: 0,
        };
        let quiet = InboxOptions {
            show_approved_updates: false,
            ..OPTIONS
        };
        let ids = |inbox: &Inbox| -> Vec<String> {
            inbox.items.iter().map(|item| item.id.clone()).collect()
        };

        let inbox = classify(&snapshot, &BTreeMap::new(), &[], quiet);
        assert_eq!(ids(&inbox), vec!["blocked", "commented"]);
        assert_eq!(inbox.badge, 2);
        let all = classify(&snapshot, &BTreeMap::new(), &[], OPTIONS);
        assert_eq!(ids(&all), vec!["approved", "blocked", "commented"]);

        // Asked again: it waits for my review like any other request.
        snapshot.requested.push(approved);
        let inbox = classify(&snapshot, &BTreeMap::new(), &[], quiet);
        assert_eq!(inbox.items[0].id, "approved");
        assert_eq!(inbox.items[0].list, InboxList::NeedsMyReview);
        assert!(inbox.items[0].re_requested);
    }

    #[test]
    fn the_tray_menu_lists_what_the_badge_counts() {
        let inbox = classify(&snapshot(), &BTreeMap::new(), &[], OPTIONS);
        let config = Config {
            tray_menu_prs: 2,
            tray_label_chars: 12,
            ..Config::default()
        };
        let entries = menu_entries(&inbox, None, &config);
        assert_eq!(entries.len(), 2);
        let first = inbox
            .items
            .iter()
            .find(|item| item.list == InboxList::NeedsMyReview)
            .expect("a request");
        assert_eq!(entries[0].pr, first.pr);
        assert!(entries
            .iter()
            .all(|entry| entry.label.chars().count() <= 13 && entry.label.ends_with('…')));

        let all = menu_entries(&inbox, None, &Config::default());
        assert_eq!(u32::try_from(all.len()).expect("small"), inbox.badge.min(5));
        let counts = waiting(&inbox);
        assert_eq!(counts.requested + counts.updated, inbox.badge);

        // The pull request of the latest notification leads, wherever it is listed.
        let last = inbox.items.last().expect("an item").pr.clone();
        let pinned = menu_entries(&inbox, Some(&last), &config);
        assert_eq!(pinned[0].pr, last);
        assert_eq!(pinned.len(), 2);
        assert_ne!(pinned[1].pr, last);
    }

    #[test]
    fn hidden_pull_requests_leave_the_badge_and_return_on_change() {
        let before = snapshot();
        let mut hidden = BTreeMap::new();
        hidden.insert("new".to_owned(), hidden_mark(&before.requested[0], true));
        hidden.insert(
            "updated".to_owned(),
            hidden_mark(&before.reviewed[1], false),
        );

        let inbox = classify(&before, &hidden, &[], OPTIONS);
        let hidden_ids: Vec<_> = inbox
            .items
            .iter()
            .filter(|item| item.hidden)
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(hidden_ids, vec!["new", "updated"]);
        assert_eq!(inbox.badge, 1);

        // A new commit on one, a repeated review request on the other.
        let mut after = snapshot();
        after.requested[0].head_sha = Sha::new("h9");
        let updated = after.reviewed[1].clone();
        after.requested.push(updated);
        prune_hidden(&mut hidden, &after);
        assert!(hidden.is_empty());
        let inbox = classify(&after, &hidden, &[], OPTIONS);
        assert!(inbox.items.iter().all(|item| !item.hidden));
        let returned = inbox
            .items
            .iter()
            .find(|item| item.id == "updated")
            .expect("item");
        assert_eq!(
            (returned.list, returned.re_requested),
            (InboxList::NeedsMyReview, true)
        );

        // Nothing changed: the marks stay.
        let mut kept = BTreeMap::new();
        kept.insert("new".to_owned(), hidden_mark(&before.requested[0], true));
        prune_hidden(&mut kept, &before);
        assert_eq!(kept.len(), 1);
        // The pull request left the inbox (merged, closed): its mark goes too.
        prune_hidden(&mut kept, &InboxSnapshot::default());
        assert!(kept.is_empty());
    }

    pub(crate) fn details(head: &str, commits: &[&str], all_commits: bool) -> PrDetails {
        PrDetails {
            head_sha: Sha::new(head),
            files: vec![
                ChangedFile {
                    path: "src/a.ts".into(),
                    additions: 300,
                    deletions: 150,
                },
                ChangedFile {
                    path: "pnpm-lock.yaml".into(),
                    additions: 900,
                    deletions: 10,
                },
                ChangedFile {
                    path: "package.json".into(),
                    additions: 1,
                    deletions: 1,
                },
            ],
            more_files: false,
            commits: commits.iter().map(|sha| Sha::new(*sha)).collect(),
            all_commits,
        }
    }

    #[test]
    fn counts_commits_after_the_reviewed_one() {
        let recent = details("h4", &["h1", "h2", "h3", "h4"], true);
        let cases = [
            (Some("h1"), CommitsAfter::Exactly(3)),
            (Some("h3"), CommitsAfter::Exactly(1)),
            (Some("h4"), CommitsAfter::Exactly(0)),
            (Some("gone"), CommitsAfter::Rewritten),
            (None, CommitsAfter::Rewritten),
        ];
        for (reviewed, expected) in cases {
            let reviewed = reviewed.map(Sha::new);
            assert_eq!(
                commits_after(&recent, reviewed.as_ref()),
                expected,
                "{reviewed:?}"
            );
        }
        let partial = details("h4", &["h2", "h3", "h4"], false);
        assert_eq!(
            commits_after(&partial, Some(&Sha::new("h0"))),
            CommitsAfter::AtLeast(3)
        );
    }

    #[test]
    fn details_fill_in_commit_counts_and_file_classes() {
        let snapshot = snapshot();
        let mut inbox = classify(&snapshot, &BTreeMap::new(), &[], OPTIONS);
        let mut loaded = BTreeMap::new();
        loaded.insert("updated".to_owned(), details("h2", &["h1", "h2"], true));
        loaded.insert("new".to_owned(), details("h1", &["h1"], true));
        // Details of an older head must not be shown for the current one.
        loaded.insert("rr".to_owned(), details("stale-head", &["h1"], true));
        enrich(&mut inbox, &snapshot, &loaded, &Config::default());

        let item = |id: &str| inbox.items.iter().find(|item| item.id == id).expect("item");
        assert_eq!(
            item("updated").commits_after,
            Some(CommitsAfter::Exactly(1))
        );
        let summary = item("updated").smart_diff.expect("summary");
        assert_eq!(
            (
                summary.core,
                summary.wiring,
                summary.boilerplate,
                summary.large
            ),
            (1, 1, 1, true)
        );
        assert_eq!(
            item("new").commits_after,
            None,
            "never reviewed: nothing to count from"
        );
        assert!(item("new").smart_diff.is_some());
        assert_eq!(
            (item("rr").commits_after, item("rr").smart_diff),
            (None, None)
        );
        assert_eq!(
            item("mine-ok").smart_diff,
            None,
            "own pull requests are not enriched"
        );
    }
}
