//! Reads the agent's progress file: untrusted, so only counts come out of it.

use serde::{Deserialize, Serialize};

/// How far the agent got; shown while it works, never relied on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RunProgress {
    pub roles_done: u32,
    pub roles_total: u32,
    pub findings: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    #[serde(default)]
    roles_done: Vec<serde_json::Value>,
    #[serde(default)]
    findings: Option<serde_json::Value>,
}

/// Only role ids of this run count, each once; anything unreadable means "unknown".
pub fn parse(text: &str, role_ids: &[String], max_findings: u32) -> Option<RunProgress> {
    let raw: Raw = serde_json::from_str(text).ok()?;
    let roles_done = role_ids
        .iter()
        .filter(|id| {
            raw.roles_done
                .iter()
                .any(|done| done.as_str() == Some(id.as_str()))
        })
        .count();
    let findings = raw
        .findings
        .and_then(|value| value.as_u64())
        .map_or(0, |count| {
            u32::try_from(count).unwrap_or(u32::MAX).min(max_findings)
        });
    Some(RunProgress {
        roles_done: u32::try_from(roles_done).unwrap_or(u32::MAX),
        roles_total: u32::try_from(role_ids.len()).unwrap_or(u32::MAX),
        findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_what_can_be_trusted() {
        let roles = vec![
            "general".to_owned(),
            "security".to_owned(),
            "tests".to_owned(),
        ];
        let cases: [(&str, Option<(u32, u32)>); 7] = [
            (r#"{"rolesDone": ["general"], "findings": 2}"#, Some((1, 2))),
            (
                r#"{"rolesDone": ["general", "general", "security"], "findings": 5}"#,
                Some((2, 5)),
            ),
            (
                r#"{"rolesDone": ["<b>x</b>", 7, "security"]}"#,
                Some((1, 0)),
            ),
            (r#"{"rolesDone": [], "findings": -3}"#, Some((0, 0))),
            (r#"{"findings": 999999}"#, Some((0, 50))),
            ("{}", Some((0, 0))),
            ("not json", None),
        ];
        for (text, expected) in cases {
            let parsed = parse(text, &roles, 50);
            assert_eq!(
                parsed.map(|p| (p.roles_done, p.findings)),
                expected,
                "{text}"
            );
            assert!(parsed.is_none_or(|p| p.roles_total == 3));
        }
    }
}
