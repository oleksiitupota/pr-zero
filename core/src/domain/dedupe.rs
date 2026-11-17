//! Merges exact duplicates only; findings that merely overlap are flagged for the human.

use super::review::{normalize_title, Finding};
use super::severity::SeverityLevels;

/// Duplicates: same file, same range, same title. Their roles are joined, the most severe level wins.
pub fn run(findings: Vec<Finding>, levels: &SeverityLevels) -> Vec<Finding> {
    let mut merged: Vec<Finding> = Vec::new();
    for finding in findings {
        match merged.iter_mut().find(|kept| is_duplicate(kept, &finding)) {
            Some(kept) => {
                for role in finding.roles {
                    if !kept.roles.contains(&role) {
                        kept.roles.push(role);
                    }
                }
                if levels.rank(&finding.severity) < levels.rank(&kept.severity) {
                    kept.severity = finding.severity;
                    kept.severity_written = finding.severity_written;
                }
                // A fix proposed by only one of the duplicates must not be lost.
                if kept.suggested_fix.is_none() {
                    kept.suggested_fix = finding.suggested_fix;
                }
            }
            None => merged.push(finding),
        }
    }
    merged.sort_by(|a, b| {
        let key = |f: &Finding| {
            (
                f.file.clone(),
                f.start_line,
                f.end_line,
                levels.rank(&f.severity),
            )
        };
        key(a).cmp(&key(b))
    });
    for index in 0..merged.len() {
        merged[index].same_place = merged
            .iter()
            .enumerate()
            .any(|(other, finding)| other != index && overlaps(finding, &merged[index]));
    }
    merged
}

fn is_duplicate(a: &Finding, b: &Finding) -> bool {
    a.file == b.file
        && a.start_line == b.start_line
        && a.end_line == b.end_line
        && normalize_title(&a.title) == normalize_title(&b.title)
}

fn overlaps(a: &Finding, b: &Finding) -> bool {
    a.file == b.file && a.start_line <= b.end_line && b.start_line <= a.end_line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::review::finding_id;
    use crate::domain::severity::SeverityId;

    fn finding(role: &str, severity: &str, file: &str, lines: (u32, u32), title: &str) -> Finding {
        Finding {
            id: finding_id(file, lines.0, lines.1, title),
            roles: vec![role.into()],
            severity: SeverityId::new(severity),
            severity_written: None,
            file: file.into(),
            start_line: lines.0,
            end_line: lines.1,
            title: title.into(),
            body: format!("from {role}"),
            suggested_fix: None,
            same_place: false,
            translation: None,
        }
    }

    #[test]
    fn merges_exact_duplicates_and_joins_roles() {
        let result = run(
            vec![
                finding("general", "minor", "a.ts", (4, 4), "SQL injection"),
                Finding {
                    suggested_fix: Some("fix from security".into()),
                    ..finding("security", "critical", "a.ts", (4, 4), "sql  injection")
                },
                finding("general", "minor", "a.ts", (4, 4), "SQL injection"),
            ],
            &SeverityLevels::default(),
        );
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].roles, vec!["general", "security"]);
        assert_eq!(result[0].severity.as_str(), "critical");
        assert_eq!(result[0].body, "from general");
        assert_eq!(
            result[0].suggested_fix.as_deref(),
            Some("fix from security")
        );
        assert!(!result[0].same_place);
    }

    #[test]
    fn keeps_similar_findings_apart_and_flags_overlap() {
        let result = run(
            vec![
                finding(
                    "general",
                    "minor",
                    "a.ts",
                    (8, 11),
                    "No authorization check",
                ),
                finding(
                    "security",
                    "critical",
                    "a.ts",
                    (8, 10),
                    "Missing authorization",
                ),
                finding("general", "nit", "a.ts", (20, 20), "Naming"),
                finding("general", "minor", "b.ts", (8, 10), "Other file"),
            ],
            &SeverityLevels::default(),
        );
        let view: Vec<_> = result
            .iter()
            .map(|f| (f.file.as_str(), f.start_line, f.end_line, f.same_place))
            .collect();
        assert_eq!(
            view,
            vec![
                ("a.ts", 8, 10, true),
                ("a.ts", 8, 11, true),
                ("a.ts", 20, 20, false),
                ("b.ts", 8, 10, false),
            ]
        );
    }

    #[test]
    fn the_more_severe_level_is_the_earlier_one_in_the_set() {
        let cases = [
            (SeverityLevels::default(), ["nit", "major"], "major"),
            (SeverityLevels::default(), ["critical", "minor"], "critical"),
            (
                SeverityLevels::legacy(),
                ["suggestion", "warning"],
                "warning",
            ),
            // An id the set does not know loses to any it knows.
            (
                SeverityLevels::legacy(),
                ["other", "suggestion"],
                "suggestion",
            ),
        ];
        for (levels, [first, second], expected) in cases {
            let merged = run(
                vec![
                    finding("general", first, "a.ts", (1, 1), "Same"),
                    finding("security", second, "a.ts", (1, 1), "Same"),
                ],
                &levels,
            );
            assert_eq!(merged.len(), 1);
            assert_eq!(merged[0].severity.as_str(), expected, "{first} + {second}");
        }
    }

    #[test]
    fn sorts_more_severe_first_on_the_same_range() {
        let result = run(
            vec![
                finding("general", "nit", "a.ts", (1, 1), "Minor"),
                finding("general", "critical", "a.ts", (1, 1), "Major"),
            ],
            &SeverityLevels::default(),
        );
        assert_eq!(result[0].title, "Major");
    }
}
