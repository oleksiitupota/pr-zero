//! Records one decision or edit the human made on a ready review.

use super::runs::{self, StateError};
use super::Deps;
use crate::domain::compose::{ComposeChange, ComposeError};
use crate::domain::pr::RunId;
use crate::domain::review;
use crate::domain::run::Run;
use crate::domain::run_state::RunStatus;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateComposeError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    Compose(#[from] ComposeError),
    #[error("reading the review failed: {0}")]
    Failed(String),
}

pub fn update_compose(
    deps: &Deps,
    run_id: &RunId,
    change: ComposeChange,
) -> Result<Run, UpdateComposeError> {
    // The change is tied to the version of the output that is on disk right now.
    let output = deps
        .run_files
        .read_output(run_id)
        .map_err(|error| UpdateComposeError::Failed(error.to_string()))?;
    let fingerprint = review::output_fingerprint(output.review.as_deref().unwrap_or_default());
    runs::update(deps, |stored| {
        let run = stored
            .get_mut(run_id.as_str())
            .ok_or(StateError::UnknownRun)?;
        if run.status != RunStatus::Ready {
            return Err(StateError::NotReady.into());
        }
        run.compose.apply_on(change, &fingerprint)?;
        Ok(run.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ingest_review::ingest_review;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::domain::compose::Decision;
    use crate::domain::review::{finding_id, Mode};
    use crate::domain::verdict::Verdict;
    use crate::fakes::{harness, sample_pr, REVIEW};
    use pollster::block_on;

    #[test]
    fn stores_changes_only_for_a_ready_run() {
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
        let run = block_on(start_review(&h.deps, input)).expect("started").id;
        let finding = finding_id("src/users/service.ts", 13, 13, "SQL injection in findUser");
        let decide = || ComposeChange::Decide {
            finding: finding.clone(),
            decision: Decision::Accepted,
        };
        assert_eq!(
            update_compose(&h.deps, &run, decide()),
            Err(StateError::NotReady.into())
        );

        h.run_files
            .agent_writes(&run, Some(&REVIEW.replace("ab12cd34", run.as_str())), true);
        ingest_review(&h.deps, &run).expect("ingested");
        update_compose(&h.deps, &run, decide()).expect("decided");
        let verdict = ComposeChange::ChooseVerdict {
            verdict: Some(Verdict::Comment),
        };
        let stored = update_compose(&h.deps, &run, verdict).expect("verdict chosen");
        assert_eq!(stored.compose.decision(&finding), Decision::Accepted);
        assert_eq!(stored.compose.verdict, Some(Verdict::Comment));
        assert_eq!(runs::get(&h.deps, &run).expect("stored"), stored);
    }

    #[test]
    fn a_rewritten_output_blocks_edits_and_publishing_until_the_human_chooses() {
        use crate::app::load_review::load_review;
        use crate::app::post_review::{post_review, PostReviewError};
        use crate::domain::compose::Drift;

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
        let run = block_on(start_review(&h.deps, input)).expect("started").id;
        let original = REVIEW.replace("ab12cd34", run.as_str());
        h.run_files.agent_writes(&run, Some(&original), true);
        ingest_review(&h.deps, &run).expect("ingested");
        let finding = finding_id("src/users/service.ts", 13, 13, "SQL injection in findUser");
        let decide = || ComposeChange::Decide {
            finding: finding.clone(),
            decision: Decision::Accepted,
        };
        update_compose(&h.deps, &run, decide()).expect("decided");
        let view = || block_on(load_review(&h.deps, &run)).expect("view");
        assert!(!view().output_changed);

        let rewritten = original.replace("Two blocking problems", "Three blocking problems");
        h.run_files.agent_writes(&run, Some(&rewritten), true);
        assert!(view().output_changed);
        assert_eq!(
            update_compose(&h.deps, &run, decide()),
            Err(ComposeError::OutputChanged.into())
        );
        assert_eq!(
            block_on(post_review(&h.deps, &run, Drift::Current)),
            Err(PostReviewError::Compose(ComposeError::OutputChanged))
        );

        update_compose(&h.deps, &run, ComposeChange::KeepDecisions).expect("kept");
        let kept = view();
        assert!(!kept.output_changed);
        assert_eq!(kept.accepted_count, 1);

        h.run_files.agent_writes(&run, Some(&original), true);
        let fresh = update_compose(&h.deps, &run, ComposeChange::StartOver).expect("reset");
        assert!(fresh.compose.decisions.is_empty());
        assert!(!view().output_changed);
    }
}
