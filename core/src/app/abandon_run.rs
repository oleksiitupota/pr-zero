//! The user gives up on a run.

use super::runs::{self, StateError};
use super::Deps;
use crate::domain::pr::RunId;
use crate::domain::run::Run;
use crate::domain::run_state::RunEvent;

pub fn abandon_run(deps: &Deps, run_id: &RunId) -> Result<Run, StateError> {
    let run = runs::apply_event(deps, run_id, RunEvent::MarkedFailed, |_| {})?;
    // The session has nothing left to do; a terminal that stays open is only an inconvenience.
    let _ = deps.run_files.ask_to_close(run_id);
    Ok(run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::runs::StateError;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::domain::review::Mode;
    use crate::domain::run_state::RunStatus;
    use crate::fakes::{harness, sample_pr};
    use pollster::block_on;

    #[test]
    fn abandons_an_active_run_once() {
        let h = harness();
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
        };
        let run = block_on(start_review(&h.deps, input)).expect("started");
        assert_eq!(
            abandon_run(&h.deps, &run.id).expect("abandoned").status,
            RunStatus::Abandoned
        );
        let closed = h.run_files.closed.lock().expect("lock").clone();
        assert_eq!(closed, vec![run.id.as_str()], "the session is asked to end");
        assert!(matches!(
            abandon_run(&h.deps, &run.id),
            Err(StateError::Transition(_))
        ));
        assert_eq!(
            abandon_run(&h.deps, &RunId::new("nope")),
            Err(StateError::UnknownRun)
        );
    }
}
