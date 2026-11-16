use std::path::PathBuf;

use crate::domain::roles::RoleSource;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("role catalog: {0}")]
pub struct RoleCatalogError(pub String);

pub trait RoleCatalog: Send + Sync {
    /// Role files that do not depend on the repository: built-in and personal ones.
    fn role_sources(&self) -> Result<Vec<RoleSource>, RoleCatalogError>;
    /// The bundled modes file; thresholds are layered on top of it.
    fn built_in_modes(&self) -> String;
    /// The user's own modes file, if they have one.
    fn personal_modes(&self) -> Result<Option<String>, RoleCatalogError>;
    /// Replaces the user's own modes file; none removes it.
    fn save_personal_modes(&self, text: Option<&str>) -> Result<(), RoleCatalogError>;
    /// Writes a role file of the user's own, replacing one with the same file name.
    fn save_personal_role(&self, file_name: &str, text: &str) -> Result<(), RoleCatalogError>;
    /// Removes a role file of the user's own; a missing one is fine.
    fn remove_personal_role(&self, file_name: &str) -> Result<(), RoleCatalogError>;
    /// The folder of the user's own role files, made when missing.
    fn personal_roles_dir(&self) -> Result<PathBuf, RoleCatalogError>;
    fn session_settings_template(&self) -> Result<String, RoleCatalogError>;
}
