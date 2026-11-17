//! Keeps only findings that point at real lines of the diff, and fits ranges to one hunk.

use super::diff_parser::{FileDiff, ParsedDiff};
use super::review::{Finding, RejectReason, RejectedFinding};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grounded {
    pub kept: Vec<Finding>,
    pub rejected: Vec<RejectedFinding>,
}

/// Where an inline comment can be attached: one line, or a range inside a single hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineAnchor {
    pub start_line: Option<u32>,
    pub line: u32,
}

pub fn apply(findings: Vec<Finding>, diff: &ParsedDiff) -> Grounded {
    let mut grounded = Grounded {
        kept: Vec::new(),
        rejected: Vec::new(),
    };
    for finding in findings {
        match check(&finding, diff) {
            None => grounded.kept.push(finding),
            Some(reason) => grounded.rejected.push(RejectedFinding {
                title: Some(finding.title),
                file: Some(finding.file),
                reason,
            }),
        }
    }
    grounded
}

fn check(finding: &Finding, diff: &ParsedDiff) -> Option<RejectReason> {
    let Some(file) = diff.files.iter().find(|file| file.path == finding.file) else {
        return Some(RejectReason::FileNotInDiff);
    };
    if !file.has_new_lines() {
        return Some(RejectReason::NoCommentableLines);
    }
    match clamp_lines(finding.start_line, finding.end_line, file) {
        Some(_) => None,
        None => Some(RejectReason::LinesOutsideDiff),
    }
}

/// Cuts the range down to the lines of the first hunk it touches; none if it touches no hunk.
pub fn clamp_lines(start_line: u32, end_line: u32, file: &FileDiff) -> Option<LineAnchor> {
    let (low, high) = (start_line.min(end_line), start_line.max(end_line));
    file.hunks.iter().find_map(|hunk| {
        let mut inside = hunk
            .new_line_numbers()
            .filter(|line| (low..=high).contains(line));
        let first = inside.next()?;
        let last = inside.last().unwrap_or(first);
        Some(LineAnchor {
            start_line: (first < last).then_some(first),
            line: last,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::diff_parser::parse;
    use crate::domain::review::finding_id;
    use crate::domain::severity::SeverityId;

    // New-version lines: hunk one covers 10..=14, hunk two covers 30..=32.
    const DIFF: &str = "\
diff --git a/src/a.ts b/src/a.ts
--- a/src/a.ts
+++ b/src/a.ts
@@ -10,4 +10,5 @@
 ctx
-old
+new
+new2
 ctx
 ctx
@@ -29,3 +30,3 @@
 ctx
-old
+new
 ctx
diff --git a/gone.ts b/gone.ts
deleted file mode 100644
--- a/gone.ts
+++ /dev/null
@@ -1 +0,0 @@
-bye
";

    fn finding(file: &str, start_line: u32, end_line: u32) -> Finding {
        Finding {
            id: finding_id(file, start_line, end_line, "t"),
            roles: vec!["general".into()],
            severity: SeverityId::new("minor"),
            severity_written: None,
            file: file.into(),
            start_line,
            end_line,
            title: "t".into(),
            body: "b".into(),
            suggested_fix: None,
            same_place: false,
            translation: None,
        }
    }

    #[test]
    fn keeps_findings_that_touch_a_hunk() {
        let diff = parse(DIFF);
        let cases = [
            (finding("src/a.ts", 11, 12), None),
            (finding("src/a.ts", 1, 10), None),
            (finding("src/a.ts", 14, 20), None),
            (finding("src/a.ts", 32, 32), None),
            (
                finding("src/a.ts", 15, 29),
                Some(RejectReason::LinesOutsideDiff),
            ),
            (
                finding("src/a.ts", 1, 9),
                Some(RejectReason::LinesOutsideDiff),
            ),
            (
                finding("src/a.ts", 40, 41),
                Some(RejectReason::LinesOutsideDiff),
            ),
            (
                finding("src/missing.ts", 1, 2),
                Some(RejectReason::FileNotInDiff),
            ),
            (
                finding("gone.ts", 1, 1),
                Some(RejectReason::NoCommentableLines),
            ),
        ];
        for (item, reason) in cases {
            let label = format!("{} {}-{}", item.file, item.start_line, item.end_line);
            let result = apply(vec![item], &diff);
            match reason {
                None => assert_eq!(
                    (result.kept.len(), result.rejected.len()),
                    (1, 0),
                    "{label}"
                ),
                Some(reason) => {
                    assert!(result.kept.is_empty(), "{label}");
                    assert_eq!(result.rejected[0].reason, reason, "{label}");
                }
            }
        }
    }

    #[test]
    fn clamps_ranges_to_one_hunk() {
        let diff = parse(DIFF);
        let file = &diff.files[0];
        let anchor = |start_line, line| Some(LineAnchor { start_line, line });
        let cases = [
            ((11, 12), anchor(Some(11), 12)),
            ((12, 12), anchor(None, 12)),
            ((1, 11), anchor(Some(10), 11)),
            ((13, 25), anchor(Some(13), 14)),
            // spans both hunks: the first one wins
            ((12, 31), anchor(Some(12), 14)),
            ((14, 30), anchor(None, 14)),
            ((20, 30), anchor(None, 30)),
            // reversed input
            ((12, 11), anchor(Some(11), 12)),
            ((15, 29), None),
        ];
        for ((start, end), expected) in cases {
            assert_eq!(clamp_lines(start, end, file), expected, "{start}-{end}");
        }
    }
}
