//! Turns the agent's raw output into what the human sees: validated, grounded, deduplicated.

use serde::Serialize;

use super::config::Config;
use super::dedupe;
use super::diff_parser::ParsedDiff;
use super::grounding;
use super::rereview::PreviousStatus;
use super::review::{self, Expected, Finding, InvalidReview, RejectedFinding};
use super::severity::SeverityLevels;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProcessedReview {
    pub summary: String,
    /// The summary in the reader's language, when the agent was asked for one.
    pub summary_translation: Option<String>,
    pub findings: Vec<Finding>,
    /// Dropped findings with the reason, shown collapsed.
    pub rejected: Vec<RejectedFinding>,
    /// Judgements on earlier comments; empty outside a re-review.
    pub previous: Vec<PreviousStatus>,
    /// The run's levels: they decide the verdict and where each finding is published.
    pub levels: SeverityLevels,
}

pub fn process(
    raw: &str,
    expected: Expected<'_>,
    diff: &ParsedDiff,
    config: &Config,
) -> Result<ProcessedReview, InvalidReview> {
    let valid = review::validate(raw, expected, config)?;
    let grounded = grounding::apply(valid.findings, diff);
    let mut rejected = valid.rejected;
    rejected.extend(grounded.rejected);
    Ok(ProcessedReview {
        summary: valid.summary,
        summary_translation: valid.summary_translation,
        findings: dedupe::run(grounded.kept, expected.levels),
        rejected,
        previous: valid.previous,
        levels: expected.levels.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::diff_parser::parse;
    use crate::domain::pr::{RunId, Sha};
    use crate::domain::review::RejectReason;

    const PATCH: &str = include_str!("../../tests/fixtures/pr-basic.patch");
    const REVIEW: &str = include_str!("../../tests/fixtures/review-basic.json");

    #[test]
    fn processes_a_review_against_a_real_patch() {
        let (run_id, head_sha) = (RunId::new("ab12cd34"), Sha::new("a7a304b0c1"));
        let levels = SeverityLevels::legacy();
        let expected = Expected {
            run_id: &run_id,
            head_sha: &head_sha,
            levels: &levels,
        };
        let processed =
            process(REVIEW, expected, &parse(PATCH), &Config::default()).expect("valid");

        let kept: Vec<_> = processed
            .findings
            .iter()
            .map(|f| {
                (
                    f.file.as_str(),
                    f.start_line,
                    f.end_line,
                    f.severity.as_str(),
                    f.roles.join("+"),
                    f.same_place,
                )
            })
            .collect();
        assert_eq!(
            kept,
            vec![
                (
                    "src/users/routes handler.ts",
                    4,
                    4,
                    "warning",
                    "general".to_owned(),
                    false
                ),
                (
                    "src/users/service.ts",
                    13,
                    13,
                    "critical",
                    "general+security".to_owned(),
                    true
                ),
                (
                    "src/users/service.ts",
                    13,
                    16,
                    "suggestion",
                    "general".to_owned(),
                    true
                ),
                // An unknown level is kept at the fallback, never dropped.
                (
                    "src/users/service.ts",
                    20,
                    20,
                    "warning",
                    "general".to_owned(),
                    false
                ),
                (
                    "src/users/service.ts",
                    24,
                    27,
                    "critical",
                    "security".to_owned(),
                    false
                ),
            ]
        );
        let dropped: Vec<_> = processed
            .rejected
            .iter()
            .map(|r| (r.file.as_deref(), r.reason.clone()))
            .collect();
        assert_eq!(
            dropped,
            vec![
                (Some("src/users/service.ts"), RejectReason::LinesOutsideDiff),
                (Some("src/db.ts"), RejectReason::FileNotInDiff),
                (Some("src/legacy/old.ts"), RejectReason::NoCommentableLines),
            ]
        );
    }
}
