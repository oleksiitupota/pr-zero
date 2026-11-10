//! Builds what the review screen shows; recomputed from the output file every time.

use std::path::Path;

use serde::Serialize;

use super::runs::{self, StateError};
use super::{settings, Deps};
use crate::domain::diff_parser::{self, ParsedDiff};
use crate::domain::ingest::{self, ProcessedReview};
use crate::domain::pr::RunId;
use crate::domain::review::{self, Expected, Finding, InvalidReason, RejectedFinding};
use crate::domain::run::Run;
use crate::domain::snippet::{self, SnippetLine};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FindingView {
    pub finding: Finding,
    pub snippet: Vec<SnippetLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    pub run: Run,
    /// The run can still be marked as failed.
    pub active: bool,
    pub summary: String,
    pub findings: Vec<FindingView>,
    pub rejected: Vec<RejectedFinding>,
    /// Why the output cannot be used; empty when it can, or when there is no output yet.
    pub invalid: Vec<InvalidReason>,
    /// The agent has signalled completion.
    pub finished: bool,
    /// What to paste into the agent's terminal when the output is unusable.
    pub repair_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoadReviewError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error("reading the review failed: {0}")]
    Failed(String),
}

pub async fn load_review(deps: &Deps, run_id: &RunId) -> Result<ReviewView, LoadReviewError> {
    let run = runs::get(deps, run_id)?;
    let mut view = ReviewView {
        active: run.status.is_active(),
        run: run.clone(),
        summary: String::new(),
        findings: Vec::new(),
        rejected: Vec::new(),
        invalid: Vec::new(),
        finished: false,
        repair_message: None,
    };
    let Some(merge_base) = &run.merge_base else {
        return Ok(view);
    };
    let output = deps
        .run_files
        .read_output(run_id)
        .map_err(|error| LoadReviewError::Failed(error.to_string()))?;
    view.finished = output.done.is_some();
    if !view.finished {
        return Ok(view);
    }
    let Some(raw) = output.review else {
        return Ok(unusable(view, vec![InvalidReason::NotJson]));
    };

    let settings = settings::load(deps)?;
    let clone = settings.clones.get(&run.pr.slug()).ok_or_else(|| {
        LoadReviewError::Failed("no local clone is known for this repository".to_owned())
    })?;
    let diff_text = deps
        .vcs
        .diff(Path::new(clone), merge_base, &run.head_sha)
        .await
        .map_err(|error| LoadReviewError::Failed(error.to_string()))?;
    let diff = diff_parser::parse(&diff_text);
    let expected = Expected {
        run_id: &run.id,
        head_sha: &run.head_sha,
    };
    match ingest::process(&raw, expected, &diff, &deps.config) {
        Ok(ProcessedReview {
            summary,
            findings,
            rejected,
        }) => {
            view.summary = summary;
            view.rejected = rejected;
            view.findings = findings
                .into_iter()
                .map(|finding| with_snippet(finding, &diff, deps.config.snippet_context_lines))
                .collect();
        }
        Err(invalid) => return Ok(unusable(view, invalid.reasons)),
    }
    Ok(view)
}

fn unusable(mut view: ReviewView, reasons: Vec<InvalidReason>) -> ReviewView {
    view.repair_message = Some(review::repair_message(&reasons));
    view.invalid = reasons;
    view
}

fn with_snippet(finding: Finding, diff: &ParsedDiff, context: u32) -> FindingView {
    let snippet = diff
        .files
        .iter()
        .find(|file| file.path == finding.file)
        .map(|file| snippet::around(file, finding.start_line, finding.end_line, context))
        .unwrap_or_default();
    FindingView { finding, snippet }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::domain::review::{Mode, Severity};
    use crate::fakes::{harness, sample_pr, Harness, REVIEW};
    use pollster::block_on;

    fn running(h: &Harness) -> RunId {
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
        };
        block_on(start_review(&h.deps, input)).expect("started").id
    }

    #[test]
    fn a_running_run_has_no_review_yet() {
        let h = harness();
        let run = running(&h);
        let view = block_on(load_review(&h.deps, &run)).expect("view");
        assert!(!view.finished && view.active);
        assert!(view.findings.is_empty() && view.invalid.is_empty());
    }

    #[test]
    fn shows_grounded_findings_with_diff_snippets() {
        let h = harness();
        let run = running(&h);
        h.run_files
            .agent_writes(&run, Some(&REVIEW.replace("ab12cd34", run.as_str())), true);
        let view = block_on(load_review(&h.deps, &run)).expect("view");

        assert!(view.finished);
        assert_eq!(view.summary, "Two blocking problems in the user service.");
        assert_eq!((view.findings.len(), view.rejected.len()), (4, 4));
        let injection = &view.findings[1];
        assert_eq!(injection.finding.severity, Severity::Critical);
        assert_eq!(injection.finding.roles, vec!["general", "security"]);
        let highlighted: Vec<_> = injection
            .snippet
            .iter()
            .filter(|line| line.highlighted)
            .collect();
        assert_eq!(highlighted.len(), 1);
        assert!(highlighted[0].text.contains("WHERE id = '${id}'"));
        assert!(view.findings.iter().all(|item| !item.snippet.is_empty()));
    }

    #[test]
    fn reports_why_the_output_is_unusable() {
        let h = harness();
        let run = running(&h);
        h.run_files.agent_writes(&run, Some(REVIEW), true);
        let view = block_on(load_review(&h.deps, &run)).expect("view");
        assert_eq!(view.invalid, vec![InvalidReason::RunIdMismatch]);
        assert!(view.findings.is_empty());
        assert!(view
            .repair_message
            .as_deref()
            .is_some_and(|text| text.contains("`runId` does not match")));

        h.run_files.agent_writes(&run, None, true);
        let view = block_on(load_review(&h.deps, &run)).expect("view");
        assert_eq!(view.invalid, vec![InvalidReason::NotJson]);
    }
}
