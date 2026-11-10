//! Stored user settings.

use std::sync::PoisonError;

use super::runs::StateError;
use super::Deps;
use crate::domain::pr::PrRef;
use crate::domain::settings::{Settings, SETTINGS_SCHEMA_VERSION};

const KEY: &str = "settings";

pub fn load(deps: &Deps) -> Result<Settings, StateError> {
    let Some(json) = deps.store.load(KEY)? else {
        return Ok(Settings::default());
    };
    let settings: Settings = serde_json::from_str(&json).map_err(|_| StateError::Corrupt(KEY))?;
    if settings.schema_version != SETTINGS_SCHEMA_VERSION {
        return Err(StateError::Corrupt(KEY));
    }
    Ok(settings)
}

/// Remembers where the local clone of a repository lives.
pub fn set_clone(deps: &Deps, pr: &PrRef, path: &str) -> Result<(), StateError> {
    let _guard = deps
        .state_lock
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut settings = load(deps)?;
    settings.clones.insert(pr.slug(), path.to_owned());
    let json = serde_json::to_string(&settings).map_err(|_| StateError::Corrupt(KEY))?;
    Ok(deps.store.save(KEY, &json)?)
}
