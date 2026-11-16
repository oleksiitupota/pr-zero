//! Merges exact duplicates only; findings that merely overlap are flagged for the human.

use super::review::{normalize_title, Finding};

/// Duplicates: same file, same range, same title. Their roles are joined, the highest severity wins.
pub fn run(findings: Vec<Finding>) -> Vec<Finding> {
    let mut merged: Vec<Finding> = Vec::new();
    for finding in findings {
        match merged.iter_mut().find(|kept| is_duplicate(kept, &finding)) {
            Some(kept) => {
                for role in finding.roles {
                    if !kept.roles.contains(&role) {
                        kept.roles.push(role);
                    }
                }
                kept.severity = kept.severity.max(finding.severity);
                // A fix proposed by only one of the duplicates must not be lost.
                if kept.suggested_fix.is_none() {
                    kept.suggested_fix = finding.suggested_fix;
                }
            }
            None => merged.push(finding),
        }
    }
    merged.sort_by(|a, b| {
        (&a.file, a.start_line, a.end_line, b.severity).cmp(&(
            &b.file,
            b.start_line,
            b.end_line,
            a.severity,
        ))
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
    use crate::domain::review::{finding_id, Severity};

    fn finding(
        role: &str,
        severity: Severity,
        file: &str,
        lines: (u32, u32),
        title: &str,
    ) -> Finding {
        Finding {
            id: finding_id(file, lines.0, lines.1, title),
            roles: vec![role.into()],
            severity,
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
        let result = run(vec![
            finding(
                "general",
                Severity::Warning,
                "a.ts",
                (4, 4),
                "SQL injection",
            ),
            Finding {
                suggested_fix: Some("fix from security".into()),
                ..finding(
                    "security",
                    Severity::Critical,
                    "a.ts",
                    (4, 4),
                    "sql  injection",
                )
            },
            finding(
                "general",
                Severity::Warning,
                "a.ts",
                (4, 4),
                "SQL injection",
            ),
        ]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].roles, vec!["general", "security"]);
        assert_eq!(result[0].severity, Severity::Critical);
        assert_eq!(result[0].body, "from general");
        assert_eq!(
            result[0].suggested_fix.as_deref(),
            Some("fix from security")
        );
        assert!(!result[0].same_place);
    }

    #[test]
    fn keeps_similar_findings_apart_and_flags_overlap() {
        let result = run(vec![
            finding(
                "general",
                Severity::Warning,
                "a.ts",
                (8, 11),
                "No authorization check",
            ),
            finding(
                "security",
                Severity::Critical,
                "a.ts",
                (8, 10),
                "Missing authorization",
            ),
            finding("general", Severity::Suggestion, "a.ts", (20, 20), "Naming"),
            finding("general", Severity::Warning, "b.ts", (8, 10), "Other file"),
        ]);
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
    fn sorts_more_severe_first_on_the_same_range() {
        let result = run(vec![
            finding("general", Severity::Suggestion, "a.ts", (1, 1), "Minor"),
            finding("general", Severity::Critical, "a.ts", (1, 1), "Major"),
        ]);
        assert_eq!(result[0].title, "Major");
    }
}
