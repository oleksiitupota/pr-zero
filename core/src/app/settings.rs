//! Stored user settings.

use std::sync::PoisonError;

use super::runs::StateError;
use super::Deps;
use crate::domain::pr::PrRef;
use crate::domain::settings::{
    Settings, OLDEST_READABLE_SETTINGS_VERSION, SETTINGS_SCHEMA_VERSION,
};
use crate::ports::store::Store;

const KEY: &str = "settings";

pub fn load(deps: &Deps) -> Result<Settings, StateError> {
    read(deps.store.as_ref())
}

/// Reads the settings straight from a store; used before the other dependencies exist.
pub fn read(store: &dyn Store) -> Result<Settings, StateError> {
    let Some(json) = store.load(KEY)? else {
        return Ok(Settings::default());
    };
    let mut settings: Settings =
        serde_json::from_str(&json).map_err(|_| StateError::Corrupt(KEY))?;
    let readable = OLDEST_READABLE_SETTINGS_VERSION..=SETTINGS_SCHEMA_VERSION;
    if !readable.contains(&settings.schema_version) {
        return Err(StateError::Corrupt(KEY));
    }
    settings.schema_version = SETTINGS_SCHEMA_VERSION;
    Ok(settings)
}

/// One read-modify-write cycle on the settings.
pub fn update(deps: &Deps, change: impl FnOnce(&mut Settings)) -> Result<Settings, StateError> {
    let _guard = deps
        .state_lock
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut settings = load(deps)?;
    change(&mut settings);
    let json = serde_json::to_string(&settings).map_err(|_| StateError::Corrupt(KEY))?;
    deps.store.save(KEY, &json)?;
    Ok(settings)
}

/// Remembers where the local clone of a repository lives.
pub fn set_clone(deps: &Deps, pr: &PrRef, path: &str) -> Result<(), StateError> {
    update(deps, |settings| {
        settings.clones.insert(pr.slug(), path.to_owned());
    })
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::harness;

    #[test]
    fn version_1_settings_get_the_new_defaults() {
        let h = harness();
        let old = r#"{"schemaVersion":1,"clones":{"a/b":"/code/b"},"agents":[],"reviewLanguage":"Ukrainian"}"#;
        h.deps.store.save(KEY, old).expect("seed");
        let settings = load(&h.deps).expect("loaded");
        assert_eq!(settings.review_language, "Ukrainian");
        assert_eq!(
            (settings.show_drafts, settings.poll_interval_secs),
            (false, 120)
        );
        let saved = update(&h.deps, |settings| settings.show_drafts = true).expect("saved");
        assert_eq!(saved.schema_version, SETTINGS_SCHEMA_VERSION);
        assert!(load(&h.deps).expect("reloaded").show_drafts);
    }
}
