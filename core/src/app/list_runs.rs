//! The runs as the list shows them, with what is known about their pull requests moving on.

use std::sync::PoisonError;

use serde::Serialize;

use super::runs::{self, StateError};
use super::Deps;
use crate::domain::compose::{self, Drift};
use crate::domain::inbox::InboxSnapshot;
use crate::domain::run::Run;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub run: Run,
    /// How the pull request moved since the run; only reported while the run still matters.
    pub drift: Drift,
}

pub fn list_runs(deps: &Deps) -> Result<Vec<RunSummary>, StateError> {
    let known = deps
        .drift_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Ok(runs::all(deps)?
        .into_iter()
        .map(|run| RunSummary {
            drift: known
                .get(&run.id)
                .copied()
                .filter(|_| run.status.is_active())
                .unwrap_or_default(),
            run,
        })
        .collect())
}

/// Compares active runs with the heads a poll has just seen; tells whether anything changed.
pub(crate) fn note_heads(deps: &Deps, snapshot: &InboxSnapshot, runs: &[Run]) -> bool {
    let details = deps
        .details_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut known = deps
        .drift_cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut changed = false;
    for run in runs.iter().filter(|run| run.status.is_active()) {
        let seen = snapshot
            .requested
            .iter()
            .chain(&snapshot.reviewed)
            .chain(&snapshot.mine)
            .find(|pr| pr.pr == run.pr);
        let Some(pr) = seen else {
            continue;
        };
        let drift = compose::drift(&run.head_sha, &pr.head_sha, details.get(&pr.id));
        let before = known.insert(run.id.clone(), drift).unwrap_or_default();
        // A count that became exact is not news; a different kind of situation is.
        changed |= !before.same_situation(drift);
    }
    changed
}
