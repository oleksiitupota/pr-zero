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
    fn session_settings_template(&self) -> Result<String, RoleCatalogError>;
}
