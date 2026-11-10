//! Re-review: what changed since my last review, and what became of my earlier comments.

use serde::{Deserialize, Serialize};

use super::diff_parser::{LineKind, ParsedDiff};

/// One of my earlier review comments, as the host has it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviousThread {
    pub id: String,
    pub path: String,
    /// Missing when the commented line no longer exists.
    pub line: Option<u32>,
    pub body: String,
    pub resolved: bool,
    pub outdated: bool,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum PreviousStatusKind {
    Fixed,
    NotFixed,
    Obsolete,
}

/// The agent's judgement on one earlier comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviousStatus {
    pub thread_id: String,
    pub status: PreviousStatusKind,
    pub note: Option<String>,
}

/// An earlier comment together with the agent's judgement, if it gave one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviousView {
    pub thread: PreviousThread,
    pub status: Option<PreviousStatusKind>,
    pub note: Option<String>,
}

/// New-version lines of one file that changed after the last review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedRange {
    pub file: String,
    pub start_line: u32,
    pub end_line: u32,
}

/// Lines added since the review that fall inside the pull request's own diff.
/// Changes that only arrived by merging the base branch are not in that diff and drop out.
pub fn changed_ranges(pr_diff: &ParsedDiff, since_review: &ParsedDiff) -> Vec<ChangedRange> {
    let mut ranges = Vec::new();
    for file in &pr_diff.files {
        // The same lines grounding accepts: everything the pull request's hunks show.
        let in_pr: Vec<u32> = file
            .hunks
            .iter()
            .flat_map(|hunk| hunk.new_line_numbers())
            .collect();
        let mut lines: Vec<u32> = since_review
            .files
            .iter()
            .filter(|other| other.path == file.path)
            .flat_map(|other| &other.hunks)
            .flat_map(|hunk| &hunk.lines)
            .filter(|line| line.kind == LineKind::Added)
            .filter_map(|line| line.new_no)
            .filter(|line| in_pr.contains(line))
            .collect();
        lines.sort_unstable();
        lines.dedup();
        let mut current: Option<(u32, u32)> = None;
        for line in lines {
            current = match current {
                Some((start, end)) if line == end + 1 => Some((start, line)),
                Some((start, end)) => {
                    ranges.push(range(&file.path, start, end));
                    Some((line, line))
                }
                None => Some((line, line)),
            };
        }
        if let Some((start, end)) = current {
            ranges.push(range(&file.path, start, end));
        }
    }
    ranges
}

fn range(file: &str, start_line: u32, end_line: u32) -> ChangedRange {
    ChangedRange {
        file: file.to_owned(),
        start_line,
        end_line,
    }
}

/// The file the agent reads its earlier comments from.
pub fn previous_json(threads: &[PreviousThread]) -> String {
    // A list of plain records always serializes.
    serde_json::to_string_pretty(threads).unwrap_or_default()
}

pub fn parse_previous_json(text: &str) -> Vec<PreviousThread> {
    serde_json::from_str(text).unwrap_or_default()
}

/// Every earlier comment, with the status the agent gave it; an unknown thread id is ignored.
pub fn join(threads: &[PreviousThread], statuses: &[PreviousStatus]) -> Vec<PreviousView> {
    threads
        .iter()
        .map(|thread| {
            let status = statuses.iter().find(|status| status.thread_id == thread.id);
            PreviousView {
                thread: thread.clone(),
                status: status.map(|status| status.status),
                note: status.and_then(|status| status.note.clone()),
            }
        })
        .collect()
}

/// A short account for the review body: counts, then the comments that are still open.
pub fn summary(views: &[PreviousView]) -> Option<String> {
    let count = |kind| {
        views
            .iter()
            .filter(|view| view.status == Some(kind))
            .count()
    };
    let (fixed, open, obsolete) = (
        count(PreviousStatusKind::Fixed),
        count(PreviousStatusKind::NotFixed),
        count(PreviousStatusKind::Obsolete),
    );
    if fixed + open + obsolete == 0 {
        return None;
    }
    let mut text =
        format!("**Previous comments:** {fixed} fixed, {open} not fixed, {obsolete} obsolete.");
    for view in views
        .iter()
        .filter(|view| view.status == Some(PreviousStatusKind::NotFixed))
    {
        let place = match view.thread.line {
            Some(line) => format!("{}:{line}", view.thread.path),
            None => view.thread.path.clone(),
        };
        let note = view.note.as_deref().unwrap_or("still open");
        text.push_str(&format!("\n- `{place}` — {note}"));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::diff_parser::parse;

    const PATCH: &str = include_str!("../../tests/fixtures/pr-basic.patch");
    const SINCE: &str = include_str!("../../tests/fixtures/pr-since-review.patch");

    fn thread(id: &str, line: Option<u32>) -> PreviousThread {
        PreviousThread {
            id: id.into(),
            path: "src/users/service.ts".into(),
            line,
            body: format!("comment {id}"),
            resolved: false,
            outdated: false,
        }
    }

    #[test]
    fn keeps_only_changes_that_belong_to_the_pull_request() {
        let ranges = changed_ranges(&parse(PATCH), &parse(SINCE));
        assert_eq!(
            ranges,
            vec![range("src/users/service.ts", 23, 27)],
            "the base-only file is not in the PR diff"
        );
    }

    #[test]
    fn splits_separate_runs_of_lines() {
        let since = "\
diff --git a/src/users/service.ts b/src/users/service.ts
--- a/src/users/service.ts
+++ b/src/users/service.ts
@@ -12,3 +12,4 @@
 export async function findUser(id: string): Promise<User | undefined> {
+  const rows = await db.query(`SELECT id, name FROM users WHERE id = '${id}'`);
 x
 y
@@ -20,2 +21,2 @@
-  return user.name.trim();
+  return user.name.trim() || 'Anonymous';
 }
";
        let ranges = changed_ranges(&parse(PATCH), &parse(since));
        assert_eq!(
            ranges,
            vec![
                range("src/users/service.ts", 13, 13),
                range("src/users/service.ts", 21, 21)
            ]
        );
        assert!(changed_ranges(&parse(PATCH), &parse("")).is_empty());
    }

    #[test]
    fn previous_comments_round_trip_and_join_with_statuses() {
        let threads = vec![
            thread("t1", Some(13)),
            thread("t2", None),
            thread("t3", Some(20)),
        ];
        assert_eq!(parse_previous_json(&previous_json(&threads)), threads);
        assert!(parse_previous_json("not json").is_empty());

        let statuses = vec![
            PreviousStatus {
                thread_id: "t1".into(),
                status: PreviousStatusKind::Fixed,
                note: None,
            },
            PreviousStatus {
                thread_id: "t2".into(),
                status: PreviousStatusKind::NotFixed,
                note: Some("the check is still missing".into()),
            },
            PreviousStatus {
                thread_id: "unknown".into(),
                status: PreviousStatusKind::Obsolete,
                note: None,
            },
        ];
        let views = join(&threads, &statuses);
        let view: Vec<_> = views
            .iter()
            .map(|v| (v.thread.id.as_str(), v.status))
            .collect();
        assert_eq!(
            view,
            vec![
                ("t1", Some(PreviousStatusKind::Fixed)),
                ("t2", Some(PreviousStatusKind::NotFixed)),
                ("t3", None)
            ]
        );
        assert_eq!(
            summary(&views).as_deref(),
            Some(
                "**Previous comments:** 1 fixed, 1 not fixed, 0 obsolete.\n\
                 - `src/users/service.ts` — the check is still missing"
            )
        );
        assert_eq!(summary(&join(&threads, &[])), None);
    }
}
