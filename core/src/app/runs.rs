//! Stored runs: typed access and the single place where a run changes status.

use std::collections::BTreeMap;
use std::sync::PoisonError;

use serde::{Deserialize, Serialize};

use super::Deps;
use crate::domain::pr::RunId;
use crate::domain::run::Run;
use crate::domain::run_state::{transition, ForbiddenTransition, RunEvent};
use crate::ports::store::StoreError;

const KEY: &str = "runs";
const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StateError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("stored document `{0}` cannot be read")]
    Corrupt(&'static str),
    #[error("unknown run")]
    UnknownRun,
    #[error(transparent)]
    Transition(#[from] ForbiddenTransition),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunsDocument {
    schema_version: u32,
    items: BTreeMap<String, Run>,
}

pub fn all(deps: &Deps) -> Result<Vec<Run>, StateError> {
    let mut runs: Vec<Run> = load(deps)?.into_values().collect();
    runs.sort_by_key(|run| std::cmp::Reverse(run.started_at));
    Ok(runs)
}

pub fn get(deps: &Deps, id: &RunId) -> Result<Run, StateError> {
    load(deps)?
        .remove(id.as_str())
        .ok_or(StateError::UnknownRun)
}

/// Applies an event through the state machine; `edit` adjusts other fields in the same write.
pub fn apply_event(
    deps: &Deps,
    id: &RunId,
    event: RunEvent,
    edit: impl FnOnce(&mut Run),
) -> Result<Run, StateError> {
    update(deps, |runs| {
        let run = runs.get_mut(id.as_str()).ok_or(StateError::UnknownRun)?;
        run.status = transition(run.status, event)?;
        edit(run);
        Ok(run.clone())
    })
}

/// One read-modify-write cycle under the state lock; nothing is saved when `change` fails.
pub(crate) fn update<T, E: From<StateError>>(
    deps: &Deps,
    change: impl FnOnce(&mut BTreeMap<String, Run>) -> Result<T, E>,
) -> Result<T, E> {
    let _guard = deps
        .state_lock
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut runs = load(deps)?;
    let result = change(&mut runs)?;
    let document = RunsDocument {
        schema_version: SCHEMA_VERSION,
        items: runs,
    };
    let json = serde_json::to_string(&document).map_err(|_| StateError::Corrupt(KEY))?;
    deps.store.save(KEY, &json).map_err(StateError::from)?;
    Ok(result)
}

fn load(deps: &Deps) -> Result<BTreeMap<String, Run>, StateError> {
    let Some(json) = deps.store.load(KEY)? else {
        return Ok(BTreeMap::new());
    };
    let document: RunsDocument =
        serde_json::from_str(&json).map_err(|_| StateError::Corrupt(KEY))?;
    if document.schema_version != SCHEMA_VERSION {
        return Err(StateError::Corrupt(KEY));
    }
    Ok(document.items)
}
