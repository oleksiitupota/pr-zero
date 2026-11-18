//! Stored user settings.

use std::sync::PoisonError;

use super::runs::StateError;
use super::Deps;
use crate::domain::jira::JiraSettingsError;
use crate::domain::pr::PrRef;
use crate::domain::settings::{
    Settings, SettingsError, SettingsPatch, OLDEST_READABLE_SETTINGS_VERSION,
    SETTINGS_SCHEMA_VERSION,
};
use crate::domain::severity::SeverityLevelsError;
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

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateSettingsError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    SeverityLevels(#[from] SeverityLevelsError),
    #[error(transparent)]
    Jira(#[from] JiraSettingsError),
}

impl From<SettingsError> for UpdateSettingsError {
    fn from(error: SettingsError) -> Self {
        match error {
            SettingsError::SeverityLevels(levels) => levels.into(),
            SettingsError::Jira(jira) => jira.into(),
        }
    }
}

/// Saves a change from the settings screen; a refused change saves nothing.
pub fn apply_patch(deps: &Deps, patch: SettingsPatch) -> Result<Settings, UpdateSettingsError> {
    try_update(deps, |settings| {
        settings
            .apply(patch, &deps.config)
            .map_err(UpdateSettingsError::from)
    })
}

/// One read-modify-write cycle on the settings.
pub fn update(deps: &Deps, change: impl FnOnce(&mut Settings)) -> Result<Settings, StateError> {
    try_update(deps, |settings| {
        change(settings);
        Ok::<(), StateError>(())
    })
}

/// Nothing is saved when the change fails.
fn try_update<E: From<StateError>>(
    deps: &Deps,
    change: impl FnOnce(&mut Settings) -> Result<(), E>,
) -> Result<Settings, E> {
    let _guard = deps
        .state_lock
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut settings = load(deps)?;
    change(&mut settings)?;
    let json = serde_json::to_string(&settings).map_err(|_| StateError::Corrupt(KEY))?;
    deps.store.save(KEY, &json).map_err(StateError::from)?;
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
        assert_eq!(
            settings.severity_levels,
            Default::default(),
            "older settings get the built-in levels"
        );
        let saved = update(&h.deps, |settings| settings.show_drafts = true).expect("saved");
        assert_eq!(saved.schema_version, SETTINGS_SCHEMA_VERSION);
        assert!(load(&h.deps).expect("reloaded").show_drafts);
    }

    #[test]
    fn a_refused_patch_saves_nothing() {
        use crate::domain::severity::SeverityLevels;
        let h = harness();
        let all_blocking = SeverityLevels::default()
            .levels()
            .iter()
            .map(|level| crate::domain::severity::SeverityLevel {
                blocks_merge: true,
                ..level.clone()
            })
            .collect();
        let patch = SettingsPatch {
            show_drafts: Some(true),
            severity_levels: Some(all_blocking),
            ..SettingsPatch::default()
        };
        assert_eq!(
            apply_patch(&h.deps, patch),
            Err(UpdateSettingsError::SeverityLevels(
                SeverityLevelsError::AllBlocking
            ))
        );
        assert!(!load(&h.deps).expect("loaded").show_drafts);
        let reset = SettingsPatch {
            reset_severity_levels: Some(true),
            show_drafts: Some(true),
            ..SettingsPatch::default()
        };
        assert!(apply_patch(&h.deps, reset).expect("saved").show_drafts);
    }
}
