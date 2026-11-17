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
/// Version 2 added the human's decisions, the own-PR mark and the published review link; 3 the
/// output fingerprint, 4 the model, 5 the effort and the preset, 6 the run's severity levels.
const SCHEMA_VERSION: u32 = 6;
/// Older documents only lack fields that have defaults, so reading them is the migration.
const OLDEST_READABLE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StateError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("stored document `{0}` cannot be read")]
    Corrupt(&'static str),
    #[error("unknown run")]
    UnknownRun,
    #[error("the run has no review to work on")]
    NotReady,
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
    if !(OLDEST_READABLE_VERSION..=SCHEMA_VERSION).contains(&document.schema_version) {
        return Err(StateError::Corrupt(KEY));
    }
    Ok(document.items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::run_state::RunStatus;
    use crate::domain::severity::SeverityLevels;
    use crate::fakes::harness;

    const VERSION_1: &str = r#"{"schemaVersion":1,"items":{"yqr2y7ey":{"id":"yqr2y7ey","pr":{"owner":"octocat","repo":"Spoon-Knife","number":42166},"title":"Update index.html and styles.css.","headSha":"a19a173","mergeBase":"d0dd1f6","mode":"standard","roleIds":["general"],"status":"ready","startedAt":1794334386365,"error":null}}}"#;

    #[test]
    fn reads_a_version_1_document_and_saves_the_current_version() {
        let h = harness();
        h.deps.store.save(KEY, VERSION_1).expect("seed");
        let run = get(&h.deps, &RunId::new("yqr2y7ey")).expect("migrated");
        assert_eq!(run.status, RunStatus::Ready);
        assert!(!run.own_pr && run.posted_url.is_none() && run.compose.decisions.is_empty());
        assert_eq!(run.model, None, "older runs used the agent's default");
        assert_eq!(
            run.severity_levels,
            SeverityLevels::legacy(),
            "older runs keep the levels they were made with"
        );

        apply_event(&h.deps, &run.id, RunEvent::MarkedFailed, |_| {}).expect("saved");
        let saved = h.deps.store.load(KEY).expect("load").expect("document");
        assert!(saved.contains(r#""schemaVersion":6"#), "{saved}");
    }

    #[test]
    fn refuses_unknown_versions_and_broken_documents() {
        for document in [r#"{"schemaVersion":7,"items":{}}"#, "{ broken"] {
            let h = harness();
            h.deps.store.save(KEY, document).expect("seed");
            assert_eq!(all(&h.deps), Err(StateError::Corrupt(KEY)), "{document}");
        }
    }
}
