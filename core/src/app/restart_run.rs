//! Gives a run up and starts the same review again.

use super::abandon_run::abandon_run;
use super::runs;
use super::start_review::{start_review, StartReviewError, StartReviewInput};
use super::Deps;
use crate::domain::pr::RunId;
use crate::domain::run::Run;

pub async fn restart_run(deps: &Deps, run_id: &RunId) -> Result<Run, StartReviewError> {
    let old = runs::get(deps, run_id)?;
    // A finished run has nothing to give up; only one active run may exist per pull request.
    if old.status.is_active() {
        abandon_run(deps, run_id)?;
    }
    let input = StartReviewInput {
        pr: old.pr,
        mode: old.mode,
        role_ids: old.role_ids,
        clone_path: None,
        model: old.model,
        effort: old.effort,
        preset: old.preset,
    };
    start_review(deps, input).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::review::Mode;
    use crate::domain::run::Effort;
    use crate::domain::run_state::RunEvent;
    use crate::domain::run_state::RunStatus;
    use crate::fakes::{harness, sample_pr};
    use pollster::block_on;

    #[test]
    fn the_new_run_repeats_the_mode_roles_and_model_and_the_old_one_is_given_up() {
        let h = harness();
        let input = StartReviewInput {
            pr: sample_pr(),
            mode: Mode::Deep,
            role_ids: vec!["general".into(), "security".into()],
            clone_path: Some("/code/web".into()),
            model: Some("opus".into()),
            effort: Effort::High,
            preset: Some("Ultra fast".into()),
        };
        let first = block_on(start_review(&h.deps, input)).expect("started");
        let second = block_on(restart_run(&h.deps, &first.id)).expect("restarted");

        assert_ne!(first.id, second.id);
        assert_eq!(
            (second.mode, second.role_ids.as_slice(), second.status),
            (Mode::Deep, first.role_ids.as_slice(), RunStatus::Running)
        );
        assert_eq!(second.model.as_deref(), Some("opus"), "the same model too");
        assert_eq!(second.effort, Effort::High, "and the same effort");
        assert_eq!(second.preset.as_deref(), Some("Ultra fast"));
        let old = runs::get(&h.deps, &first.id).expect("kept");
        assert_eq!(old.status, RunStatus::Abandoned);

        // Restarting what is already given up just starts again.
        let abandoned = runs::apply_event(&h.deps, &second.id, RunEvent::MarkedFailed, |_| {})
            .expect("abandoned");
        let third = block_on(restart_run(&h.deps, &abandoned.id)).expect("restarted");
        assert_eq!(third.status, RunStatus::Running);
    }
}
