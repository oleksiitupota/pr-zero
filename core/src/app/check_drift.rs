//! Asks the host whether the pull request moved after a run started.

use std::sync::PoisonError;

use super::runs::{self, StateError};
use super::Deps;
use crate::domain::compose::{self, Drift};
use crate::domain::pr::{PullRequest, RunId};
use crate::domain::run::Run;
use crate::ports::git_host::GitHostError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CheckDriftError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    GitHost(#[from] GitHostError),
}

/// The pull request as it is now, and how far it is from the reviewed commit; remembered for the screen.
pub(crate) async fn fetch(deps: &Deps, run: &Run) -> Result<(PullRequest, Drift), GitHostError> {
    let pull_request = deps.git_host.pr(&run.pr).await?;
    // The commit list is only needed once the head has moved.
    let details = if pull_request.head_sha == run.head_sha {
        None
    } else {
        let loaded = deps
            .git_host
            .pr_details(std::slice::from_ref(&run.pr))
            .await?;
        loaded.into_iter().next().map(|(_, details)| details)
    };
    let drift = compose::drift(&run.head_sha, &pull_request.head_sha, details.as_ref());
    deps.drift_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(run.id.clone(), drift);
    Ok((pull_request, drift))
}

/// What the last check found; a run never checked counts as current.
pub(crate) fn remembered(deps: &Deps, run_id: &RunId) -> Drift {
    deps.drift_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(run_id)
        .copied()
        .unwrap_or_default()
}

pub async fn check_drift(deps: &Deps, run_id: &RunId) -> Result<Drift, CheckDriftError> {
    let run = runs::get(deps, run_id)?;
    Ok(fetch(deps, &run).await?.1)
}
