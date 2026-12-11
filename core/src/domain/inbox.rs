//! Sorts the pull requests that involve the viewer into the lists of the inbox.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::config::Config;
use super::pr::{PrRef, PrState, RunId, Sha, Timestamp};
use super::run::Run;
use super::severity::{SeverityLevel, SeverityLevels};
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
    pub state: PrState,
    pub is_draft: bool,
    pub head_sha: Sha,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub updated_at: String,
    pub labels: Vec<String>,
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
    /// Recently merged or closed ones I reviewed; they only show in the overview.
    pub closed_reviewed: Vec<InboxPr>,
    /// My own recently merged or closed ones; they only show in the overview.
    pub closed_mine: Vec<InboxPr>,
    /// Results the host has beyond what one page returned, summed over the open searches.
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

/// Whose pull request a row is about: someone's that I review, or my own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum PrSide {
    Review,
    Mine,
}

/// Where a pull request is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum PrStage {
    Open,
    Draft,
    Merged,
    Closed,
}

/// Who has the next move on a pull request that is still open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Turn {
    Mine,
    Others,
    /// Approved and waiting only to be merged.
    Approved,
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
    /// The list that asks something of me; none for a row that only shows in the overview.
    pub list: Option<InboxList>,
    pub side: PrSide,
    pub stage: PrStage,
    pub turn: Turn,
    pub pr: PrRef,
    pub title: String,
    pub url: String,
    pub author: String,
    pub is_draft: bool,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub updated_at: String,
    /// Whole days since the pull request last changed.
    pub idle_days: u32,
    /// It waits for my review and has not moved for too long.
    pub stale: bool,
    pub labels: Vec<String>,
    /// Review was requested again after I had already reviewed.
    pub re_requested: bool,
    pub my_review: MyReviewStatus,
    /// A run of the agent that is in progress or waiting for me.
    pub agent_run: Option<RunId>,
    pub hidden: bool,
    /// Someone else's open pull request: it can be reviewed.
    pub reviewable: bool,
    /// It waits for my review, so it can be put aside until it changes.
    pub hideable: bool,
    /// Its place in my review queue, from one.
    pub queued: Option<u32>,
    /// How much was pushed after my review; known once the details are loaded.
    pub commits_after: Option<CommitsAfter>,
    /// The lines those commits changed; known when their number is exact.
    pub lines_after: Option<LinesAfter>,
    /// Threads I opened where someone answered and I have not; known once the details are loaded.
    pub replies_waiting: Option<u32>,
    /// Reviewers' threads still open, by level; known once the details are loaded.
    pub open_threads: Option<OpenThreads>,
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
    /// The size of each loaded commit, in the same order.
    pub commit_lines: Vec<CommitLines>,
    /// How each review thread stands.
    pub threads: Vec<ThreadTail>,
    /// The pull request's last change when these details were read; a later change reads them again.
    pub as_of: String,
}

/// What one commit changed; a merge carries other people's work and is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommitLines {
    pub additions: u32,
    pub deletions: u32,
    pub merge: bool,
}

/// Who opened a review thread and who spoke last in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadTail {
    pub opened_by: String,
    pub last_by: String,
    pub resolved: bool,
    /// The first line of the comment that opened it; only a severity tag is read from it.
    pub opening_line: String,
}

/// Review threads nobody closed yet, opened by someone other than the author.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenThreads {
    pub total: u32,
    /// Only the levels that have threads, most severe first.
    pub levels: Vec<ThreadLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ThreadLevel {
    pub label: String,
    pub count: u32,
    pub blocks_merge: bool,
}

/// Other review tools' words, and this app's older ones, for the mildest level.
const MILD_WORDS: [&str; 5] = ["trivial", "nitpick", "nit", "info", "suggestion"];

/// The level a comment names in its first line, in the form this app or CodeRabbit posts it.
pub fn thread_level<'a>(line: &str, levels: &'a SeverityLevels) -> Option<&'a SeverityLevel> {
    let line = line.trim();
    let mut candidates: Vec<&str> = Vec::new();
    if let Some((label, _)) = line
        .strip_prefix("**")
        .and_then(|rest| rest.split_once(':'))
    {
        candidates.push(label);
    }
    let tags = line
        .split('|')
        .map(str::trim)
        .filter(|part| part.starts_with('_'));
    candidates.extend(tags.map(|part| part.trim_matches('_')));
    candidates.into_iter().find_map(|candidate| {
        let word = candidate
            .trim_start_matches(|c: char| !c.is_alphanumeric())
            .trim()
            .to_lowercase();
        let named = |level: &&SeverityLevel| {
            level.id.as_str() == word
                || level
                    .name
                    .as_deref()
                    .is_some_and(|name| name.trim().to_lowercase() == word)
        };
        let found = levels.levels().iter().find(named);
        let mild = || {
            levels
                .levels()
                .last()
                .filter(|_| MILD_WORDS.contains(&word.as_str()))
        };
        // The older default level in the middle.
        let middle = || levels.fallback().filter(|_| word == "warning");
        found.or_else(mild).or_else(middle)
    })
}

/// Counts the open threads of reviewers by the level their first comment names.
pub fn open_threads(details: &PrDetails, author: &str, levels: &SeverityLevels) -> OpenThreads {
    let mut counts = vec![0_u32; levels.levels().len()];
    let mut total = 0_u32;
    let open = details
        .threads
        .iter()
        .filter(|thread| !thread.resolved && thread.opened_by != author);
    for thread in open {
        total = total.saturating_add(1);
        if let Some(level) = thread_level(&thread.opening_line, levels) {
            let rank = levels.rank(&level.id);
            if let Some(count) = counts.get_mut(rank) {
                *count = count.saturating_add(1);
            }
        }
    }
    let levels = levels
        .levels()
        .iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(level, count)| ThreadLevel {
            label: levels.label(&level.id),
            count,
            blocks_merge: level.blocks_merge,
        })
        .collect();
    OpenThreads { total, levels }
}

/// Lines added and removed by the commits that came after my review, merges left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LinesAfter {
    pub additions: u32,
    pub deletions: u32,
}

/// Threads I opened that are still open and where someone else spoke last.
pub fn replies_waiting(details: &PrDetails, viewer: &str) -> u32 {
    let waiting = details.threads.iter().filter(|thread| {
        !thread.resolved && thread.opened_by == viewer && thread.last_by != viewer
    });
    u32::try_from(waiting.count()).unwrap_or(u32::MAX)
}

/// The size of what was pushed after my review; none unless the number of commits is exact.
pub fn lines_after(details: &PrDetails, after: CommitsAfter) -> Option<LinesAfter> {
    let CommitsAfter::Exactly(count) = after else {
        return None;
    };
    let count = usize::try_from(count).ok()?;
    let first = details.commit_lines.len().checked_sub(count)?;
    let pushed = details.commit_lines[first..]
        .iter()
        .filter(|lines| !lines.merge);
    Some(pushed.fold(
        LinesAfter {
            additions: 0,
            deletions: 0,
        },
        |sum, lines| LinesAfter {
            additions: sum.additions.saturating_add(lines.additions),
            deletions: sum.deletions.saturating_add(lines.deletions),
        },
    ))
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
    levels: &SeverityLevels,
) {
    for item in &mut inbox.items {
        let pr = snapshot
            .reviewed
            .iter()
            .chain(&snapshot.requested)
            .chain(&snapshot.mine)
            .find(|pr| pr.id == item.id);
        let (Some(pr), Some(found)) = (pr, details.get(&item.id)) else {
            continue;
        };
        if found.head_sha == pr.head_sha {
            item.open_threads = Some(open_threads(found, &item.author, levels));
        }
    }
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
        let replies = replies_waiting(found, &snapshot.viewer);
        item.replies_waiting = Some(replies);
        // An answer in my thread hands the move back to me, even where no list asks.
        if replies > 0 && item.turn == Turn::Others {
            item.turn = Turn::Mine;
        }
        if matches!(item.my_review, MyReviewStatus::ReviewedThenUpdated { .. }) {
            let reviewed =
                significant_review(&pr.my_reviews).and_then(|review| review.commit.as_ref());
            let after = commits_after(found, reviewed);
            item.commits_after = Some(after);
            item.lines_after = lines_after(found, after);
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
    pub stats: InboxStats,
    /// The pull request I meant to review next; starting it is always my click.
    pub queue_next: Option<QueueNext>,
    /// Every repository the poll saw, for choosing which ones to look at now.
    pub repos: Vec<RepoChoice>,
    /// A list of repositories is in force; otherwise everything the host returns is shown.
    pub repos_listed: bool,
}

/// The head of my review queue and how many wait in it, the head included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueNext {
    pub id: String,
    pub url: String,
    pub title: String,
    pub waiting: u32,
}

/// A pull request can wait in the queue while it can be reviewed and no run of the agent holds it.
pub fn can_queue(item: &InboxItem) -> bool {
    item.reviewable && item.agent_run.is_none()
}

/// Numbers the queued rows in order and names the first; returns the ids that still belong.
pub fn apply_queue(inbox: &mut Inbox, queue: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for id in queue {
        let waits = inbox
            .items
            .iter()
            .any(|item| &item.id == id && can_queue(item));
        if waits && !kept.contains(id) {
            kept.push(id.clone());
        }
    }
    let waiting = u32::try_from(kept.len()).unwrap_or(u32::MAX);
    for item in &mut inbox.items {
        let place = kept.iter().position(|id| id == &item.id);
        item.queued = place.and_then(|place| u32::try_from(place + 1).ok());
    }
    let first = kept.first();
    let head = first.and_then(|id| inbox.items.iter().find(|item| &item.id == id));
    inbox.queue_next = head.map(|item| QueueNext {
        id: item.id.clone(),
        url: item.url.clone(),
        title: item.title.clone(),
        waiting,
    });
    kept
}

/// The inbox in four numbers, without the rows I put aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct InboxStats {
    /// Pull requests waiting for my review.
    pub waiting: u32,
    /// Those of them that have not moved for too long.
    pub stale: u32,
    /// The longest any of them has gone without a change, in days.
    pub longest_idle_days: u32,
    /// My own open pull requests where others have the next move.
    pub mine_waiting: u32,
}

fn stats(items: &[InboxItem]) -> InboxStats {
    let count = |wanted: &dyn Fn(&&InboxItem) -> bool| {
        u32::try_from(items.iter().filter(wanted).count()).unwrap_or(u32::MAX)
    };
    let waiting = |item: &&InboxItem| waits_for_me(item);
    InboxStats {
        waiting: count(&waiting),
        stale: count(&|item| waiting(item) && item.stale),
        longest_idle_days: items
            .iter()
            .filter(waiting)
            .map(|item| item.idle_days)
            .max()
            .unwrap_or(0),
        mine_waiting: count(&|item| {
            item.side == PrSide::Mine
                && item.turn == Turn::Others
                && matches!(item.stage, PrStage::Open | PrStage::Draft)
        }),
    }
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
        closed_reviewed: keep(&snapshot.closed_reviewed),
        closed_mine: keep(&snapshot.closed_mine),
        not_shown: snapshot.not_shown,
        sso_hidden_orgs: snapshot.sso_hidden_orgs,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxOptions {
    pub show_drafts: bool,
    /// Also list pull requests that changed after I approved them.
    pub show_approved_updates: bool,
    pub now: Timestamp,
    /// A pull request waiting for my review is stale after this many days without a change.
    pub stale_after_days: u32,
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

/// The review search knows my reviews; its copy of a pull request is used when both have it.
fn richer_copy<'a>(snapshot: &'a InboxSnapshot, pr: &'a InboxPr) -> &'a InboxPr {
    snapshot
        .reviewed
        .iter()
        .find(|other| other.id == pr.id)
        .unwrap_or(pr)
}

fn stage(pr: &InboxPr) -> PrStage {
    match pr.state {
        PrState::Merged => PrStage::Merged,
        PrState::Closed => PrStage::Closed,
        PrState::Open if pr.is_draft => PrStage::Draft,
        PrState::Open => PrStage::Open,
    }
}

/// Who moves next: a list asks me, an approval asks nobody, anything else waits for others.
fn turn(list: Option<InboxList>, side: PrSide, my_review: &MyReviewStatus) -> Turn {
    use MyReviewStatus::{Reviewed, ReviewedThenUpdated};
    let approved_by_me = matches!(
        my_review,
        Reviewed {
            state: ReviewState::Approved,
            ..
        } | ReviewedThenUpdated {
            state: ReviewState::Approved
        }
    );
    match list {
        Some(InboxList::ReadyToMerge) => Turn::Approved,
        Some(_) => Turn::Mine,
        None if side == PrSide::Review && approved_by_me => Turn::Approved,
        None => Turn::Others,
    }
}

const MS_PER_DAY: i64 = 86_400_000;

/// Whole days from a host timestamp ("2026-11-10T10:00:00Z") to now; zero when it cannot be read.
pub fn idle_days(updated_at: &str, now: Timestamp) -> u32 {
    let number =
        |range: std::ops::Range<usize>| -> Option<i64> { updated_at.get(range)?.parse().ok() };
    let read = || -> Option<i64> {
        let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
        let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
        // A Gregorian date to days since 1970; the constants are the lengths of its cycles.
        let year = if month <= 2 { year - 1 } else { year };
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let shifted_month = if month > 2 { month - 3 } else { month + 9 };
        let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        let days = era * 146_097 + day_of_era - 719_468;
        Some(days * MS_PER_DAY + (hour * 3_600 + minute * 60 + second) * 1_000)
    };
    let elapsed = read().map_or(0, |at| now.0.saturating_sub(at));
    u32::try_from(elapsed.max(0) / MS_PER_DAY).unwrap_or(u32::MAX)
}

/// The UTC calendar day that many days before now, as the host's search writes dates.
pub fn closed_since(now: Timestamp, days: u32) -> String {
    let day = now.0.div_euclid(MS_PER_DAY) - i64::from(days);
    // Days since 1970 to a Gregorian date; the constants are the lengths of its cycles.
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

/// Counted by the badge: someone waits for my review, and I have not put it aside.
fn waits_for_me(item: &InboxItem) -> bool {
    !item.hidden
        && matches!(
            item.list,
            Some(InboxList::NeedsMyReview | InboxList::UpdatedAfterMyReview)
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
            .filter(|item| item.list == Some(list) && waits_for_me(item));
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
            Some(list) => item.list == Some(list) && waits_for_me(item) && !is_pinned(item),
            // Only a row that asks something of me leads the menu.
            None => is_pinned(item) && item.list.is_some(),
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
    let mut push = |pr: &InboxPr, list: Option<InboxList>, side: PrSide, requested: bool| {
        if !seen.insert(pr.id.clone()) {
            return;
        }
        let my_review = my_review_status(pr);
        let waits_for_review = matches!(
            list,
            Some(InboxList::NeedsMyReview | InboxList::UpdatedAfterMyReview)
        );
        let idle_days = idle_days(&pr.updated_at, options.now);
        items.push(InboxItem {
            id: pr.id.clone(),
            list,
            side,
            stage: stage(pr),
            turn: turn(list, side, &my_review),
            pr: pr.pr.clone(),
            title: pr.title.clone(),
            url: pr.url.clone(),
            author: pr.author.clone(),
            is_draft: pr.is_draft,
            additions: pr.additions,
            deletions: pr.deletions,
            changed_files: pr.changed_files,
            updated_at: pr.updated_at.clone(),
            idle_days,
            stale: waits_for_review && idle_days >= options.stale_after_days,
            labels: pr.labels.clone(),
            re_requested: requested && my_review != MyReviewStatus::NotReviewed,
            my_review,
            agent_run: runs
                .iter()
                .find(|run| run.pr == pr.pr && run.status.is_active())
                .map(|run| run.id.clone()),
            // Only a row that waits for me can be put aside.
            hidden: waits_for_review && hidden.get(&pr.id) == Some(&hidden_mark(pr, requested)),
            reviewable: side == PrSide::Review && pr.state == PrState::Open,
            hideable: waits_for_review,
            queued: None,
            commits_after: None,
            lines_after: None,
            replies_waiting: None,
            open_threads: None,
            smart_diff: None,
            health: pr.health,
            local_clone: false,
        });
    };
    let richer = |pr| richer_copy(snapshot, pr);

    for pr in snapshot.requested.iter().map(richer) {
        // A draft I chose not to see asks nothing of me yet; it stays in the overview.
        if !pr.is_draft || options.show_drafts {
            push(pr, Some(InboxList::NeedsMyReview), PrSide::Review, true);
        }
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
            push(
                pr,
                Some(InboxList::UpdatedAfterMyReview),
                PrSide::Review,
                false,
            );
        }
    }
    for pr in &snapshot.mine {
        if let Some(list) = own_list(pr) {
            push(pr, Some(list), PrSide::Mine, false);
        }
    }

    // Everything else asks nothing of me: it follows, the most recently changed first.
    let requested = snapshot.requested.iter().map(richer);
    let reviewed = snapshot.reviewed.iter().chain(&snapshot.closed_reviewed);
    let mine = snapshot.mine.iter().chain(&snapshot.closed_mine);
    let mut rest: Vec<(&InboxPr, PrSide, bool)> = requested
        .map(|pr| (pr, PrSide::Review, true))
        .chain(reviewed.map(|pr| (pr, PrSide::Review, false)))
        .chain(mine.map(|pr| (pr, PrSide::Mine, false)))
        .collect();
    rest.sort_by(|a, b| b.0.updated_at.cmp(&a.0.updated_at));
    for (pr, side, requested) in rest {
        push(pr, None, side, requested);
    }

    let badge = items.iter().filter(|item| waits_for_me(item)).count();
    Inbox {
        viewer: snapshot.viewer.clone(),
        stats: stats(&items),
        items,
        badge: u32::try_from(badge).unwrap_or(u32::MAX),
        not_shown: snapshot.not_shown,
        sso_hidden_orgs: snapshot.sso_hidden_orgs,
        repos: repo_choices(snapshot, &[], &[]),
        queue_next: None,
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
            state: PrState::Open,
            is_draft: false,
            head_sha: Sha::new(head),
            additions: 10,
            deletions: 2,
            changed_files: 3,
            updated_at: "2026-11-10T10:00:00Z".into(),
            labels: Vec::new(),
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
        now: NOON,
        stale_after_days: 2,
    };

    /// 2026-11-10T12:00:00Z: two hours after the sample pull requests last changed.
    pub(crate) const NOON: Timestamp = Timestamp(1_794_312_000_000);

    /// The rows that ask something of me, with their lists; overview-only rows are left out.
    fn lists(inbox: &Inbox) -> Vec<(&str, InboxList)> {
        inbox
            .items
            .iter()
            .filter_map(|item| Some((item.id.as_str(), item.list?)))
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
            closed_reviewed: Vec::new(),
            closed_mine: Vec::new(),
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
        let listed = inbox.items.iter().filter(|item| item.list.is_some());
        let reviewable: Vec<_> = listed.map(|item| item.reviewable).collect();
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

    fn active_run() -> Run {
        Run {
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
        }
    }

    #[test]
    fn marks_pull_requests_that_have_an_agent_run() {
        let run = active_run();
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
            closed_reviewed: Vec::new(),
            closed_mine: Vec::new(),
            not_shown: 0,
            sso_hidden_orgs: 0,
        };
        let quiet = InboxOptions {
            show_approved_updates: false,
            ..OPTIONS
        };
        let ids = |inbox: &Inbox| -> Vec<String> {
            lists(inbox)
                .iter()
                .map(|(id, _)| (*id).to_owned())
                .collect()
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
        assert_eq!(inbox.items[0].list, Some(InboxList::NeedsMyReview));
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
            .find(|item| item.list == Some(InboxList::NeedsMyReview))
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
        let mut listed = inbox.items.iter().filter(|item| item.list.is_some());
        let last = listed.next_back().expect("an item").pr.clone();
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
            (Some(InboxList::NeedsMyReview), true)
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

    /// A snapshot where every kind of row that asks nothing of me is present once.
    fn with_overview_rows(mut snapshot: InboxSnapshot) -> InboxSnapshot {
        let at = |mut pr: InboxPr, updated: &str| {
            pr.updated_at = updated.into();
            pr
        };
        let closed = |id: &str, number: u32, state: PrState, updated: &str| {
            let mut pr = at(pr(id, number, "h1"), updated);
            pr.state = state;
            pr
        };
        let mut draft = at(pr("o-draft", 90, "h1"), "2026-11-01T00:00:00Z");
        draft.is_draft = true;
        snapshot.requested.push(draft);
        snapshot.reviewed.push(with_reviews(
            at(pr("o-approved", 91, "h1"), "2026-11-05T00:00:00Z"),
            vec![review("o1", ReviewState::Approved, false, Some("h1"))],
        ));
        snapshot.reviewed.push(with_reviews(
            at(pr("o-blocked", 92, "h1"), "2026-11-03T00:00:00Z"),
            vec![review(
                "o2",
                ReviewState::ChangesRequested,
                true,
                Some("h1"),
            )],
        ));
        snapshot
            .mine
            .push(at(pr("o-mine", 93, "h1"), "2026-11-04T00:00:00Z"));
        snapshot.closed_reviewed.push(closed(
            "o-merged",
            94,
            PrState::Merged,
            "2026-11-06T00:00:00Z",
        ));
        snapshot.closed_mine.push(closed(
            "o-closed",
            95,
            PrState::Closed,
            "2026-11-02T00:00:00Z",
        ));
        snapshot
    }

    #[test]
    fn rows_that_ask_nothing_follow_the_lists_newest_first() {
        let inbox = classify(
            &with_overview_rows(InboxSnapshot::default()),
            &BTreeMap::new(),
            &[],
            OPTIONS,
        );
        let rows: Vec<_> = inbox
            .items
            .iter()
            .map(|item| {
                (
                    item.id.as_str(),
                    item.list,
                    item.side,
                    item.stage,
                    item.turn,
                )
            })
            .collect();
        use {
            PrSide::{Mine, Review},
            PrStage::{Closed, Draft, Merged, Open},
        };
        assert_eq!(
            rows,
            vec![
                ("o-merged", None, Review, Merged, Turn::Others),
                ("o-approved", None, Review, Open, Turn::Approved),
                ("o-mine", None, Mine, Open, Turn::Others),
                ("o-blocked", None, Review, Open, Turn::Others),
                ("o-closed", None, Mine, Closed, Turn::Others),
                ("o-draft", None, Review, Draft, Turn::Others),
            ]
        );
        let flags = |id: &str| {
            let item = inbox.items.iter().find(|item| item.id == id).expect("row");
            (item.reviewable, item.hideable, item.hidden)
        };
        assert_eq!(flags("o-approved"), (true, false, false));
        assert_eq!(flags("o-draft"), (true, false, false));
        assert_eq!(flags("o-merged"), (false, false, false));
        assert_eq!(flags("o-mine"), (false, false, false));
    }

    #[test]
    fn a_listed_row_says_whose_turn_it_is() {
        let mut approved = pr("ready", 1, "h1");
        approved.decision = Some(ReviewState::Approved);
        let mut blocked = pr("blocked", 2, "h1");
        blocked.decision = Some(ReviewState::ChangesRequested);
        let mut draft = pr("draft", 3, "h1");
        draft.is_draft = true;
        let snapshot = InboxSnapshot {
            requested: vec![pr("asked", 4, "h1"), draft],
            mine: vec![approved, blocked],
            ..InboxSnapshot::default()
        };
        let shown = InboxOptions {
            show_drafts: true,
            ..OPTIONS
        };
        let inbox = classify(&snapshot, &BTreeMap::new(), &[], shown);
        let rows: Vec<_> = inbox
            .items
            .iter()
            .map(|item| {
                (
                    item.id.as_str(),
                    item.list,
                    item.stage,
                    item.turn,
                    item.hideable,
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                (
                    "asked",
                    Some(InboxList::NeedsMyReview),
                    PrStage::Open,
                    Turn::Mine,
                    true
                ),
                (
                    "draft",
                    Some(InboxList::NeedsMyReview),
                    PrStage::Draft,
                    Turn::Mine,
                    true
                ),
                (
                    "ready",
                    Some(InboxList::ReadyToMerge),
                    PrStage::Open,
                    Turn::Approved,
                    false
                ),
                (
                    "blocked",
                    Some(InboxList::ChangesRequested),
                    PrStage::Open,
                    Turn::Mine,
                    false
                ),
            ]
        );
    }

    #[test]
    fn overview_rows_change_nothing_that_asks_for_attention() {
        let plain = snapshot();
        let more = with_overview_rows(snapshot());
        let mut hidden = BTreeMap::new();
        hidden.insert(
            "o-approved".to_owned(),
            hidden_mark(&more.reviewed[more.reviewed.len() - 2], false),
        );
        let before = classify(&plain, &BTreeMap::new(), &[], OPTIONS);
        let after = classify(&more, &hidden, &[], OPTIONS);

        assert_eq!(lists(&after), lists(&before));
        assert_eq!(after.badge, before.badge);
        assert_eq!(waiting(&after), waiting(&before));
        let config = Config::default();
        assert_eq!(
            menu_entries(&after, None, &config),
            menu_entries(&before, None, &config)
        );
        assert_eq!(
            crate::domain::notify_diff::events(&more, &after),
            crate::domain::notify_diff::events(&plain, &before)
        );
        assert!(
            after.items.iter().all(|item| !item.hidden),
            "a mark on an overview row does nothing"
        );
        for id in ["o-mine", "o-merged", "o-draft"] {
            let pinned = after
                .items
                .iter()
                .find(|item| item.id == id)
                .map(|item| &item.pr);
            assert!(pinned.is_some(), "{id} is in the overview");
            assert_eq!(
                menu_entries(&after, pinned, &config),
                menu_entries(&before, None, &config),
                "{id} never leads the menu"
            );
        }
    }

    #[test]
    fn counts_whole_days_without_a_change() {
        let day = MS_PER_DAY;
        let cases = [
            ("2026-11-10T12:00:00Z", NOON.0, 0),
            ("2026-11-10T10:00:00Z", NOON.0, 0),
            ("2026-11-09T12:00:00Z", NOON.0, 1),
            ("2026-11-08T12:00:01Z", NOON.0, 1),
            ("2026-10-31T12:00:00Z", NOON.0, 10),
            ("2024-02-29T00:00:00Z", 1_709_298_000_000, 1),
            ("2026-11-11T12:00:00Z", NOON.0, 0),
            ("1970-01-01T00:00:00Z", 3 * day, 3),
            ("", NOON.0, 0),
            ("not a date at all!!", NOON.0, 0),
        ];
        for (updated_at, now, expected) in cases {
            assert_eq!(
                idle_days(updated_at, Timestamp(now)),
                expected,
                "{updated_at}"
            );
        }
    }

    #[test]
    fn stale_rows_and_the_four_numbers() {
        let aged = |id: &str, number: u32, updated: &str| {
            let mut pr = pr(id, number, "h1");
            pr.updated_at = updated.into();
            pr
        };
        let mut mine_waiting = aged("mine-waiting", 5, "2026-10-01T12:00:00Z");
        mine_waiting.is_draft = true;
        let mut mine_blocked = aged("mine-blocked", 6, "2026-10-01T12:00:00Z");
        mine_blocked.decision = Some(ReviewState::ChangesRequested);
        let snapshot = InboxSnapshot {
            requested: vec![
                aged("fresh", 1, "2026-11-09T13:00:00Z"),
                aged("edge", 2, "2026-11-08T12:00:00Z"),
                aged("old", 3, "2026-11-01T12:00:00Z"),
                aged("put-aside", 4, "2026-10-01T12:00:00Z"),
            ],
            reviewed: vec![aged("quiet", 7, "2026-10-01T12:00:00Z")],
            mine: vec![mine_waiting, mine_blocked],
            ..InboxSnapshot::default()
        };
        let mut hidden = BTreeMap::new();
        hidden.insert(
            "put-aside".to_owned(),
            hidden_mark(&snapshot.requested[3], true),
        );
        let inbox = classify(&snapshot, &hidden, &[], OPTIONS);
        let rows: Vec<_> = inbox
            .items
            .iter()
            .map(|item| (item.id.as_str(), item.idle_days, item.stale))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("fresh", 0, false),
                ("edge", 2, true),
                ("old", 9, true),
                ("put-aside", 40, true),
                ("mine-blocked", 40, false),
                ("quiet", 40, false),
                ("mine-waiting", 40, false),
            ],
            "only a row that waits for my review goes stale"
        );
        assert_eq!(
            inbox.stats,
            InboxStats {
                waiting: 3,
                stale: 2,
                longest_idle_days: 9,
                mine_waiting: 1,
            },
            "the row put aside is not counted"
        );
        assert_eq!(
            classify(&InboxSnapshot::default(), &hidden, &[], OPTIONS).stats,
            InboxStats::default()
        );
    }

    #[test]
    fn the_queue_keeps_my_order_and_only_what_can_still_be_reviewed() {
        let run = active_run();
        let ids = |list: &[&str]| list.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        // What is queued, the runs, what stays, and who leads.
        type Case<'a> = (&'a [&'a str], &'a [Run], &'a [&'a str], Option<&'a str>);
        let cases: [Case; 5] = [
            (&[], &[], &[], None),
            (
                &["updated", "new"],
                &[],
                &["updated", "new"],
                Some("updated"),
            ),
            (
                &["new", "gone", "new", "updated"],
                &[],
                &["new", "updated"],
                Some("new"),
            ),
            // A run holds the first one: the next in line leads.
            (
                &["updated", "new"],
                std::slice::from_ref(&run),
                &["new"],
                Some("new"),
            ),
            // My own pull request is not something I review.
            (&["mine-blocked"], &[], &[], None),
        ];
        for (queue, runs, kept, next) in cases {
            let mut inbox = classify(&snapshot(), &BTreeMap::new(), runs, OPTIONS);
            assert_eq!(apply_queue(&mut inbox, &ids(queue)), ids(kept), "{queue:?}");
            assert_eq!(inbox.queue_next.as_ref().map(|next| next.id.as_str()), next);
            let waiting = inbox.queue_next.as_ref().map_or(0, |next| next.waiting);
            assert_eq!(waiting as usize, kept.len());
            for item in &inbox.items {
                let place = kept
                    .iter()
                    .position(|id| *id == item.id)
                    .map(|place| place as u32 + 1);
                assert_eq!(item.queued, place, "{}", item.id);
            }
        }
    }

    #[test]
    fn the_queue_changes_nothing_that_asks_for_attention() {
        let plain = classify(&snapshot(), &BTreeMap::new(), &[], OPTIONS);
        let mut queued = plain.clone();
        apply_queue(&mut queued, &["new".to_owned()]);
        assert_eq!((queued.badge, queued.stats), (plain.badge, plain.stats));
        let config = Config::default();
        assert_eq!(
            menu_entries(&queued, None, &config),
            menu_entries(&plain, None, &config)
        );
        let lists = |inbox: &Inbox| {
            inbox
                .items
                .iter()
                .map(|item| (item.id.clone(), item.list))
                .collect::<Vec<_>>()
        };
        assert_eq!(lists(&queued), lists(&plain));
    }

    #[test]
    fn reads_the_level_a_comment_names_in_its_first_line() {
        let levels = SeverityLevels::default();
        let cases = [
            ("**Major: the total is rounded twice**", Some("major")),
            ("  **critical: leaks the token**", Some("critical")),
            ("_⚠️ Potential issue_ | _🔴 Critical_", Some("critical")),
            ("_🛠️ Refactor suggestion_ | _🟠 Major_", Some("major")),
            ("_🧹 Nitpick_ | _🔵 Trivial_", Some("nit")),
            ("**Nit: rename this**", Some("nit")),
            ("**Suggestion: Test comment from PR Zero**", Some("nit")),
            ("**Warning: an older comment**", Some("minor")),
            ("**Note: see the other thread**", None),
            ("This is a minor thing, but…", None),
            ("**Potential issue**", None),
            ("", None),
        ];
        for (line, expected) in cases {
            let found = thread_level(line, &levels).map(|level| level.id.as_str());
            assert_eq!(found, expected, "{line}");
        }
    }

    #[test]
    fn counts_reviewers_open_threads_by_level() {
        let levels = SeverityLevels::default();
        let thread = |opened_by: &str, resolved: bool, line: &str| ThreadTail {
            opened_by: opened_by.into(),
            last_by: opened_by.into(),
            resolved,
            opening_line: line.into(),
        };
        let mut found = details("h1", &["h1"], true);
        assert_eq!(open_threads(&found, "me", &levels), OpenThreads::default());
        found.threads = vec![
            thread("alice", false, "**Minor: a narrow case**"),
            thread("alice", false, "**Critical: data loss**"),
            thread("bob", false, "_⚠️ Potential issue_ | _🔴 Critical_"),
            thread("bob", false, "Why is this here?"),
            thread("bob", true, "**Critical: fixed already**"),
            thread("me", false, "**Major: my own note**"),
        ];
        let level = |label: &str, count, blocks_merge| ThreadLevel {
            label: label.into(),
            count,
            blocks_merge,
        };
        assert_eq!(
            open_threads(&found, "me", &levels),
            OpenThreads {
                total: 4,
                levels: vec![level("Critical", 2, true), level("Minor", 1, false)],
            }
        );
    }

    #[test]
    fn counts_threads_where_i_owe_an_answer() {
        let thread = |opened_by: &str, last_by: &str, resolved: bool| ThreadTail {
            opened_by: opened_by.into(),
            last_by: last_by.into(),
            resolved,
            opening_line: String::new(),
        };
        let mut found = details("h1", &["h1"], true);
        assert_eq!(replies_waiting(&found, "me"), 0);
        found.threads = vec![
            thread("me", "alice", false),
            thread("me", "me", false),
            thread("me", "alice", true),
            thread("alice", "bob", false),
            thread("me", "bob", false),
        ];
        assert_eq!(replies_waiting(&found, "me"), 2);
        assert_eq!(replies_waiting(&found, "alice"), 1);
    }

    #[test]
    fn sums_the_lines_pushed_after_my_review_without_merges() {
        let lines = |additions, deletions, merge| CommitLines {
            additions,
            deletions,
            merge,
        };
        let mut found = details("h4", &["h1", "h2", "h3", "h4"], true);
        found.commit_lines = vec![
            lines(100, 100, false),
            lines(10, 1, false),
            lines(5_000, 4_000, true),
            lines(3, 2, false),
        ];
        let sum = |additions, deletions| {
            Some(LinesAfter {
                additions,
                deletions,
            })
        };
        let cases = [
            (CommitsAfter::Exactly(0), sum(0, 0)),
            (CommitsAfter::Exactly(1), sum(3, 2)),
            (CommitsAfter::Exactly(3), sum(13, 3)),
            (CommitsAfter::Exactly(4), sum(113, 103)),
            (CommitsAfter::Exactly(5), None),
            (CommitsAfter::AtLeast(2), None),
            (CommitsAfter::Rewritten, None),
        ];
        for (after, expected) in cases {
            assert_eq!(lines_after(&found, after), expected, "{after:?}");
        }
        found.commit_lines.clear();
        assert_eq!(
            lines_after(&found, CommitsAfter::Exactly(1)),
            None,
            "sizes were not loaded"
        );
    }

    #[test]
    fn muted_repositories_lose_their_closed_pull_requests_too() {
        let mut elsewhere = pr("gone", 7, "h1");
        elsewhere.pr.repo = "api".into();
        elsewhere.state = PrState::Merged;
        let snapshot = InboxSnapshot {
            closed_reviewed: vec![elsewhere.clone()],
            closed_mine: vec![elsewhere, pr("kept", 8, "h1")],
            ..InboxSnapshot::default()
        };
        let shown = without_repos(&snapshot, &["acme/api".to_owned()]);
        assert!(shown.closed_reviewed.is_empty());
        assert_eq!(shown.closed_mine.len(), 1);
        assert_eq!(shown.closed_mine[0].id, "kept");
    }

    #[test]
    fn the_cutoff_for_closed_pull_requests_is_a_utc_day() {
        let cases = [
            (46_800_000, 0, "1970-01-01"),
            (1_796_821_200_000, 0, "2026-12-09"),
            (1_796_821_200_000, 14, "2026-11-25"),
            (1_709_298_000_000, 1, "2024-02-29"),
            (1_799_154_000_000, 14, "2026-12-22"),
        ];
        for (now, days, expected) in cases {
            assert_eq!(closed_since(Timestamp(now), days), expected);
        }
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
            commit_lines: Vec::new(),
            threads: Vec::new(),
            as_of: String::new(),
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
        enrich(
            &mut inbox,
            &snapshot,
            &loaded,
            &Config::default(),
            &SeverityLevels::default(),
        );

        let item = |id: &str| inbox.items.iter().find(|item| item.id == id).expect("item");
        assert_eq!(
            item("updated").commits_after,
            Some(CommitsAfter::Exactly(1))
        );
        assert_eq!(item("updated").replies_waiting, Some(0));
        let wider = with_overview_rows(snapshot.clone());
        let mut answered = classify(&wider, &BTreeMap::new(), &[], OPTIONS);
        let mut with_reply = details("h1", &["h1"], true);
        with_reply.threads = vec![ThreadTail {
            opened_by: "me".into(),
            last_by: "alice".into(),
            resolved: false,
            opening_line: "**Major: a real problem**".into(),
        }];
        let mut replies = BTreeMap::new();
        replies.insert("o-blocked".to_owned(), with_reply.clone());
        replies.insert("o-approved".to_owned(), with_reply);
        enrich(
            &mut answered,
            &wider,
            &replies,
            &Config::default(),
            &SeverityLevels::default(),
        );
        let threads = |id: &str| {
            let found = answered.items.iter().find(|item| item.id == id);
            found.and_then(|item| item.open_threads.clone())
        };
        let major = ThreadLevel {
            label: "Major".into(),
            count: 1,
            blocks_merge: true,
        };
        assert_eq!(
            threads("o-blocked"),
            Some(OpenThreads {
                total: 1,
                levels: vec![major]
            }),
            "my own pull request shows what reviewers left open"
        );
        let turn = |id: &str| {
            let found = answered.items.iter().find(|item| item.id == id);
            found.map(|item| item.turn)
        };
        assert_eq!(
            turn("o-blocked"),
            Some(Turn::Mine),
            "an answer makes it my move"
        );
        assert_eq!(
            turn("o-approved"),
            Some(Turn::Approved),
            "an approval stays one"
        );
        assert_eq!(
            item("updated").lines_after,
            None,
            "no sizes in these details"
        );
        assert_eq!(
            item("rr").replies_waiting,
            None,
            "details of another head say nothing"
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
