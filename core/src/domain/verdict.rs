//! The verdict the app suggests; the human always confirms it with an explicit click.

use super::severity::{SeverityId, SeverityLevels};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Approve,
    Comment,
    RequestChanges,
}

/// From the accepted findings only: a level that blocks merging asks for changes, none at all approves.
pub fn suggest<'a>(
    accepted: impl IntoIterator<Item = &'a SeverityId>,
    levels: &SeverityLevels,
) -> Verdict {
    let mut verdict = Verdict::Approve;
    for severity in accepted {
        if levels.blocks_merge(severity) {
            return Verdict::RequestChanges;
        }
        verdict = Verdict::Comment;
    }
    verdict
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_from_the_blocking_property_of_accepted_levels() {
        let cases: [(SeverityLevels, &[&str], Verdict); 9] = [
            (SeverityLevels::default(), &[], Verdict::Approve),
            (SeverityLevels::default(), &["nit"], Verdict::Comment),
            (
                SeverityLevels::default(),
                &["minor", "nit"],
                Verdict::Comment,
            ),
            (
                SeverityLevels::default(),
                &["nit", "major"],
                Verdict::RequestChanges,
            ),
            (
                SeverityLevels::default(),
                &["critical"],
                Verdict::RequestChanges,
            ),
            (
                SeverityLevels::legacy(),
                &["suggestion", "warning"],
                Verdict::Comment,
            ),
            (
                SeverityLevels::legacy(),
                &["warning", "critical"],
                Verdict::RequestChanges,
            ),
            // A level the set does not know never blocks.
            (SeverityLevels::legacy(), &["major"], Verdict::Comment),
            (SeverityLevels::legacy(), &[], Verdict::Approve),
        ];
        for (levels, accepted, expected) in cases {
            let ids: Vec<SeverityId> = accepted.iter().map(|id| SeverityId::new(*id)).collect();
            assert_eq!(suggest(&ids, &levels), expected, "{accepted:?}");
        }
    }
}
