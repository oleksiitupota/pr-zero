use crate::domain::roles::RoleSource;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("role catalog: {0}")]
pub struct RoleCatalogError(pub String);

pub trait RoleCatalog: Send + Sync {
    /// Role files that do not depend on the repository: built-in and personal ones.
    fn role_sources(&self) -> Result<Vec<RoleSource>, RoleCatalogError>;
    fn session_settings_template(&self) -> Result<String, RoleCatalogError>;
}
