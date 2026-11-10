//! The verdict the app suggests; the human always confirms it with an explicit click.

use super::review::Severity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Approve,
    Comment,
    RequestChanges,
}

/// From the accepted findings only: any critical one asks for changes, none at all approves.
pub fn suggest(accepted: impl IntoIterator<Item = Severity>) -> Verdict {
    match accepted.into_iter().max() {
        None => Verdict::Approve,
        Some(Severity::Critical) => Verdict::RequestChanges,
        Some(Severity::Warning | Severity::Suggestion) => Verdict::Comment,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Severity::{Critical, Suggestion, Warning};

    #[test]
    fn suggests_from_accepted_severities() {
        let cases: [(&[Severity], Verdict); 5] = [
            (&[], Verdict::Approve),
            (&[Suggestion], Verdict::Comment),
            (&[Warning, Suggestion], Verdict::Comment),
            (&[Suggestion, Critical, Warning], Verdict::RequestChanges),
            (&[Critical], Verdict::RequestChanges),
        ];
        for (accepted, expected) in cases {
            assert_eq!(suggest(accepted.iter().copied()), expected, "{accepted:?}");
        }
    }
}
