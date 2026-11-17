//! Builds what the review screen shows; recomputed from the output file every time.

use std::path::Path;

use serde::Serialize;

use super::runs::{self, StateError};
use super::{check_drift, settings, Deps};
use crate::domain::compose::{self, Decision, Drift, Limits};
use crate::domain::diff_parser::{self, ParsedDiff};
use crate::domain::ingest::{self, ProcessedReview};
use crate::domain::pr::RunId;
use crate::domain::progress::{self, RunProgress};
use crate::domain::rereview::{self, PreviousView};
use crate::domain::review::{self, Expected, Finding, InvalidReason, RejectedFinding};
use crate::domain::run::Run;
use crate::domain::run_state::RunStatus;
use crate::domain::severity::SeverityLevel;
use crate::domain::snippet::{self, SnippetLine};
use crate::domain::verdict::Verdict;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FindingView {
    pub finding: Finding,
    pub snippet: Vec<SnippetLine>,
    pub decision: Decision,
    /// The text that would be published: the agent's, or the human's rewrite.
    pub body: String,
    /// Where the finding's level stands in the run's levels, from the most severe.
    pub level_rank: u32,
}

/// A level of the run, with how many findings it has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LevelView {
    pub level: SeverityLevel,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    pub run: Run,
    /// The run can still be marked as failed.
    pub active: bool,
    /// The review can be edited and published.
    pub can_post: bool,
    pub summary: String,
    /// The agent's summary in the reading language; shown next to the summary, never published.
    pub summary_translation: Option<String>,
    pub findings: Vec<FindingView>,
    pub rejected: Vec<RejectedFinding>,
    /// What the app would pick from the accepted findings; never published without a click.
    pub suggested_verdict: Verdict,
    pub allowed_verdicts: Vec<Verdict>,
    /// What a click on "post" would publish: the explicit choice, or the suggestion.
    pub verdict: Verdict,
    pub accepted_count: u32,
    /// An approval with nothing accepted: remind the human to check the agent read the diff.
    pub approve_unchecked: bool,
    /// Why the output cannot be used; empty when it can, or when there is no output yet.
    pub invalid: Vec<InvalidReason>,
    /// The agent has signalled completion.
    pub finished: bool,
    /// What to paste into the agent's terminal when the output is unusable.
    pub repair_message: Option<String>,
    /// Re-review: my earlier comments with the agent's judgement on each.
    pub previous: Vec<PreviousView>,
    /// How the pull request moved since the run, as of the last check with the host.
    pub drift: Drift,
    /// The agent rewrote its output after the human's decisions; they must choose what to keep.
    pub output_changed: bool,
    /// How far the agent got, while it works and has said so.
    pub progress: Option<RunProgress>,
    /// The run's own levels, from the most severe; filters and badges come from these.
    pub levels: Vec<LevelView>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoadReviewError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error("reading the review failed: {0}")]
    Failed(String),
}

/// The agent's output for a run, as far as it got.
pub(crate) enum Loaded {
    NotFinished,
    Invalid(Vec<InvalidReason>),
    Ready {
        review: ProcessedReview,
        diff: ParsedDiff,
        previous: Vec<PreviousView>,
        /// Which version of the output this is.
        fingerprint: String,
    },
}

pub(crate) async fn load_output(deps: &Deps, run: &Run) -> Result<Loaded, LoadReviewError> {
    let Some(merge_base) = &run.merge_base else {
        return Ok(Loaded::NotFinished);
    };
    let output = deps
        .run_files
        .read_output(&run.id)
        .map_err(|error| LoadReviewError::Failed(error.to_string()))?;
    if output.done.is_none() {
        return Ok(Loaded::NotFinished);
    }
    let Some(raw) = output.review else {
        return Ok(Loaded::Invalid(vec![InvalidReason::NotJson]));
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
        levels: &run.severity_levels,
    };
    Ok(match ingest::process(&raw, expected, &diff, &deps.config) {
        Ok(review) => {
            let threads = output
                .previous
                .as_deref()
                .map(rereview::parse_previous_json)
                .unwrap_or_default();
            let previous = rereview::join(&threads, &review.previous);
            Loaded::Ready {
                review,
                diff,
                previous,
                fingerprint: review::output_fingerprint(&raw),
            }
        }
        Err(invalid) => Loaded::Invalid(invalid.reasons),
    })
}

pub async fn load_review(deps: &Deps, run_id: &RunId) -> Result<ReviewView, LoadReviewError> {
    let run = runs::get(deps, run_id)?;
    // The host is asked separately; until then the run is taken as current.
    let drift = check_drift::remembered(deps, run_id);
    let limits = Limits {
        own_pr: run.own_pr,
        stale: !drift.is_current(),
    };
    let mut view = ReviewView {
        active: run.status.is_active(),
        can_post: run.status == RunStatus::Ready,
        summary: String::new(),
        summary_translation: None,
        findings: Vec::new(),
        rejected: Vec::new(),
        suggested_verdict: Verdict::Comment,
        allowed_verdicts: compose::allowed_verdicts(limits),
        verdict: Verdict::Comment,
        accepted_count: 0,
        approve_unchecked: false,
        invalid: Vec::new(),
        finished: false,
        repair_message: None,
        previous: Vec::new(),
        drift,
        output_changed: false,
        progress: None,
        levels: level_views(&run, &[]),
        run,
    };
    if view.run.status == RunStatus::Running {
        view.progress = deps
            .run_files
            .read_output(&view.run.id)
            .ok()
            .and_then(|output| output.progress)
            .and_then(|text| {
                progress::parse(&text, &view.run.role_ids, deps.config.max_progress_findings)
            });
    }
    match load_output(deps, &view.run).await? {
        Loaded::NotFinished => {}
        Loaded::Invalid(reasons) => {
            view.finished = true;
            view.repair_message = Some(review::repair_message(&reasons));
            view.invalid = reasons;
        }
        Loaded::Ready {
            review,
            diff,
            previous,
            fingerprint,
        } => {
            let state = &view.run.compose;
            view.output_changed = state.output_changed(&fingerprint);
            view.previous = previous;
            view.finished = true;
            view.summary = state.summary(&review).to_owned();
            view.summary_translation = review.summary_translation.clone();
            view.suggested_verdict = compose::suggested_verdict(&review, state, limits);
            view.verdict = compose::effective_verdict(&review, state, limits);
            view.accepted_count = compose::accepted_count(&review, state);
            view.approve_unchecked = view.verdict == Verdict::Approve && view.accepted_count == 0;
            view.findings = review
                .findings
                .iter()
                .map(|finding| FindingView {
                    snippet: snippet_for(finding, &diff, deps.config.snippet_context_lines),
                    decision: state.decision(&finding.id),
                    body: state.body(finding).to_owned(),
                    level_rank: count(review.levels.rank(&finding.severity)),
                    finding: finding.clone(),
                })
                .collect();
            view.levels = level_views(&view.run, &review.findings);
            // Findings of one file stay together, top of the file first.
            view.findings.sort_by(|a, b| {
                let key = |item: &FindingView| (item.finding.file.clone(), item.finding.start_line);
                key(a).cmp(&key(b))
            });
            view.rejected = review.rejected;
        }
    }
    Ok(view)
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn level_views(run: &Run, findings: &[Finding]) -> Vec<LevelView> {
    run.severity_levels
        .levels()
        .iter()
        .map(|level| LevelView {
            count: count(findings.iter().filter(|f| f.severity == level.id).count()),
            level: level.clone(),
        })
        .collect()
}

fn snippet_for(finding: &Finding, diff: &ParsedDiff, context: u32) -> Vec<SnippetLine> {
    diff.files
        .iter()
        .find(|file| file.path == finding.file)
        .map(|file| snippet::around(file, finding.start_line, finding.end_line, context))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::domain::review::Mode;
    use crate::fakes::{harness, sample_pr, Harness, REVIEW};
    use pollster::block_on;

    fn running(h: &Harness) -> RunId {
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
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
    fn a_running_run_shows_how_far_the_agent_got() {
        let h = harness();
        let run = running(&h);
        let view = block_on(load_review(&h.deps, &run)).expect("view");
        assert_eq!(view.progress, None, "nothing said yet");

        h.run_files
            .agent_progress(&run, r#"{"rolesDone": ["general"], "findings": 2}"#);
        let view = block_on(load_review(&h.deps, &run)).expect("view");
        assert_eq!(
            view.progress,
            Some(RunProgress {
                roles_done: 1,
                roles_total: 1,
                findings: 2
            })
        );
    }

    #[test]
    fn shows_grounded_findings_with_diff_snippets() {
        let h = harness();
        let run = running(&h);
        h.run_files
            .agent_writes(&run, Some(&REVIEW.replace("ab12cd34", run.as_str())), true);
        crate::app::ingest_review::ingest_review(&h.deps, &run).expect("ingested");
        let view = block_on(load_review(&h.deps, &run)).expect("view");

        assert!(view.finished);
        assert_eq!(view.summary, "Two blocking problems in the user service.");
        assert_eq!((view.findings.len(), view.rejected.len()), (5, 3));
        let injection = view
            .findings
            .iter()
            .find(|item| item.finding.title == "SQL injection in findUser")
            .expect("kept");
        assert_eq!(
            (injection.finding.severity.as_str(), injection.level_rank),
            ("critical", 0)
        );
        let levels: Vec<_> = view
            .levels
            .iter()
            .map(|item| (item.level.id.as_str(), item.count))
            .collect();
        assert_eq!(
            levels,
            vec![("critical", 2), ("major", 0), ("minor", 2), ("nit", 1)],
            "a new run takes the levels from the settings"
        );
        let unknown = view
            .findings
            .iter()
            .find(|item| item.finding.title == "Unknown severity")
            .expect("kept");
        assert_eq!(
            (
                unknown.finding.severity.as_str(),
                unknown.finding.severity_written.as_deref()
            ),
            ("minor", Some("BLOCKER"))
        );
        assert_eq!(injection.finding.roles, vec!["general", "security"]);
        let highlighted: Vec<_> = injection
            .snippet
            .iter()
            .filter(|line| line.highlighted)
            .collect();
        assert_eq!(highlighted.len(), 1);
        assert!(highlighted[0].text.contains("WHERE id = '${id}'"));
        assert!(view.findings.iter().all(|item| !item.snippet.is_empty()));
        assert!(
            view.findings
                .windows(2)
                .all(|pair| pair[0].finding.file <= pair[1].finding.file),
            "grouped by file"
        );
        assert!(view.can_post);
        assert_eq!(
            view.suggested_verdict,
            Verdict::Approve,
            "nothing is accepted yet"
        );
        assert!(view
            .findings
            .iter()
            .all(|item| item.decision == Decision::Pending));
        assert_eq!(injection.body, injection.finding.body);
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
