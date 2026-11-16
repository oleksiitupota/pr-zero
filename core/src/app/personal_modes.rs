//! The user's own thresholds for suggesting a mode and preselecting roles.

use serde::Serialize;

use super::Deps;
use crate::domain::modes::{self, Thresholds};
use crate::ports::role_catalog::RoleCatalogError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModeSettings {
    /// What applies now, before a repository adds its own file.
    pub values: Thresholds,
    /// What the app ships with.
    pub defaults: Thresholds,
    /// Lines of the user's file that were not understood.
    pub unused_lines: Vec<String>,
}

pub fn mode_settings(deps: &Deps) -> Result<ModeSettings, RoleCatalogError> {
    let mut config = deps.config.clone();
    modes::apply_file(&mut config, &deps.roles.built_in_modes());
    let defaults = Thresholds::of(&config);
    let personal = deps.roles.personal_modes()?.unwrap_or_default();
    let unused_lines = modes::apply_file(&mut config, &personal);
    Ok(ModeSettings {
        values: Thresholds::of(&config),
        defaults,
        unused_lines,
    })
}

/// Stores what differs from the shipped numbers; nothing differing removes the user's file.
pub fn save_mode_settings(
    deps: &Deps,
    wanted: Thresholds,
) -> Result<ModeSettings, RoleCatalogError> {
    let defaults = mode_settings(deps)?.defaults;
    let file = modes::file_for(&wanted, &defaults);
    deps.roles.save_personal_modes(file.as_deref())?;
    mode_settings(deps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::harness;

    #[test]
    fn saves_the_differences_and_goes_back_to_the_defaults() {
        let h = harness();
        let start = mode_settings(&h.deps).expect("settings");
        assert_eq!(start.values, start.defaults);
        assert_eq!(start.defaults.quick_max_core_lines, 200);

        let wanted = Thresholds {
            large_pr_files: 30,
            ..start.defaults
        };
        let saved = save_mode_settings(&h.deps, wanted).expect("saved");
        assert_eq!((saved.values, saved.defaults), (wanted, start.defaults));
        let file = h.roles.modes.lock().expect("lock").clone();
        assert_eq!(file.as_deref(), Some("large_pr_files: 30\n"));

        let reset = save_mode_settings(&h.deps, start.defaults).expect("reset");
        assert_eq!(reset.values, start.defaults);
        assert_eq!(
            *h.roles.modes.lock().expect("lock"),
            None,
            "the file is gone"
        );
    }

    #[test]
    fn reports_lines_of_my_file_that_mean_nothing() {
        let h = harness();
        *h.roles.modes.lock().expect("lock") = Some("large_pr_files: 9\nnonsense\n".into());
        let settings = mode_settings(&h.deps).expect("settings");
        assert_eq!(settings.values.large_pr_files, 9);
        assert_eq!(settings.unused_lines, vec!["nonsense"]);
    }
}
