//! Reacts to the agent's completion marker: validates the output and moves the run on.

use super::runs::{self, StateError};
use super::Deps;
use crate::domain::pr::RunId;
use crate::domain::review::{self, Expected, InvalidReason};
use crate::domain::run_state::{RunEvent, RunStatus};
use crate::ports::run_files::RunFilesError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestOutcome {
    /// No completion marker yet, or the run no longer waits for output.
    Ignored,
    Ready,
    Invalid(Vec<InvalidReason>),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IngestError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    RunFiles(#[from] RunFilesError),
}

pub fn ingest_review(deps: &Deps, run_id: &RunId) -> Result<IngestOutcome, IngestError> {
    let run = runs::get(deps, run_id)?;
    if !matches!(
        run.status,
        RunStatus::Running | RunStatus::Invalid | RunStatus::Ready
    ) {
        return Ok(IngestOutcome::Ignored);
    }
    let output = deps.run_files.read_output(run_id)?;
    if output.done.is_none() {
        return Ok(IngestOutcome::Ignored);
    }
    let expected = Expected {
        run_id: &run.id,
        head_sha: &run.head_sha,
        levels: &run.severity_levels,
    };
    let checked = match output.review {
        Some(raw) => review::validate(&raw, expected, &deps.config).map(|_| ()),
        None => Err(review::InvalidReview {
            reasons: vec![InvalidReason::NotJson],
        }),
    };
    match checked {
        Ok(()) => {
            runs::apply_event(deps, run_id, RunEvent::OutputValid, |_| {})?;
            // The review is in; a terminal that stays open is only an inconvenience.
            let _ = deps.run_files.ask_to_close(run_id);
            Ok(IngestOutcome::Ready)
        }
        Err(invalid) => {
            runs::apply_event(deps, run_id, RunEvent::OutputInvalid, |_| {})?;
            Ok(IngestOutcome::Invalid(invalid.reasons))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::abandon_run::abandon_run;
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

    /// The fixture names another run; this rewrites it for the run under test.
    fn review_for(run: &RunId) -> String {
        REVIEW.replace("ab12cd34", run.as_str())
    }

    fn closed(h: &Harness) -> Vec<String> {
        h.run_files.closed.lock().expect("lock").clone()
    }

    fn status(h: &Harness, run: &RunId) -> RunStatus {
        runs::get(&h.deps, run).expect("stored").status
    }

    #[test]
    fn waits_for_the_completion_marker() {
        let h = harness();
        let run = running(&h);
        assert_eq!(ingest_review(&h.deps, &run), Ok(IngestOutcome::Ignored));
        h.run_files
            .agent_writes(&run, Some(&review_for(&run)), false);
        assert_eq!(ingest_review(&h.deps, &run), Ok(IngestOutcome::Ignored));
        assert_eq!(status(&h, &run), RunStatus::Running);
    }

    #[test]
    fn valid_output_makes_the_run_ready() {
        let h = harness();
        let run = running(&h);
        h.run_files
            .agent_writes(&run, Some(&review_for(&run)), true);
        assert_eq!(ingest_review(&h.deps, &run), Ok(IngestOutcome::Ready));
        assert_eq!(status(&h, &run), RunStatus::Ready);
        assert_eq!(closed(&h), vec![run.as_str()], "the session may end");
    }

    #[test]
    fn invalid_output_can_be_fixed_and_a_ready_run_can_break_again() {
        let h = harness();
        let run = running(&h);

        h.run_files.agent_writes(&run, Some("{ broken"), true);
        assert_eq!(
            ingest_review(&h.deps, &run),
            Ok(IngestOutcome::Invalid(vec![InvalidReason::NotJson]))
        );
        assert_eq!(status(&h, &run), RunStatus::Invalid);
        assert!(closed(&h).is_empty(), "the terminal is needed for the fix");

        h.run_files.agent_writes(&run, Some(REVIEW), true);
        assert_eq!(
            ingest_review(&h.deps, &run),
            Ok(IngestOutcome::Invalid(vec![InvalidReason::RunIdMismatch])),
            "output of another run is not accepted"
        );

        h.run_files
            .agent_writes(&run, Some(&review_for(&run)), true);
        assert_eq!(ingest_review(&h.deps, &run), Ok(IngestOutcome::Ready));

        h.run_files.agent_writes(&run, None, true);
        assert_eq!(
            ingest_review(&h.deps, &run),
            Ok(IngestOutcome::Invalid(vec![InvalidReason::NotJson])),
            "a marker without an output file"
        );
        assert_eq!(status(&h, &run), RunStatus::Invalid);
    }

    #[test]
    fn output_of_an_abandoned_run_is_ignored() {
        let h = harness();
        let run = running(&h);
        abandon_run(&h.deps, &run).expect("abandoned");
        h.run_files
            .agent_writes(&run, Some(&review_for(&run)), true);
        assert_eq!(ingest_review(&h.deps, &run), Ok(IngestOutcome::Ignored));
        assert_eq!(status(&h, &run), RunStatus::Abandoned);
    }

    #[test]
    fn unknown_run_is_an_error() {
        let h = harness();
        assert_eq!(
            ingest_review(&h.deps, &RunId::new("nope")),
            Err(IngestError::State(StateError::UnknownRun))
        );
    }
}
