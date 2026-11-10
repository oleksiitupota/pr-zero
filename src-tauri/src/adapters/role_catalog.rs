//! Roles and the session settings template bundled with the app.

use pr_zero_core::ports::role_catalog::{RoleCatalog, RoleCatalogError, RoleSource};

const BUILT_IN_ROLES: &[(&str, &str)] = &[(
    "built-in/general.md",
    include_str!("../../../assets/roles/general.md"),
)];
const SESSION_SETTINGS_TEMPLATE: &str =
    include_str!("../../../assets/session-settings.template.json");

pub struct BundledCatalog;

impl RoleCatalog for BundledCatalog {
    fn role_sources(&self) -> Result<Vec<RoleSource>, RoleCatalogError> {
        Ok(BUILT_IN_ROLES
            .iter()
            .map(|(name, text)| RoleSource {
                name: (*name).to_owned(),
                text: (*text).to_owned(),
            })
            .collect())
    }

    fn session_settings_template(&self) -> Result<String, RoleCatalogError> {
        Ok(SESSION_SETTINGS_TEMPLATE.to_owned())
    }
}
