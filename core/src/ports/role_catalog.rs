#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("role catalog: {0}")]
pub struct RoleCatalogError(pub String);

/// A role file as found, before parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleSource {
    pub name: String,
    pub text: String,
}

pub trait RoleCatalog: Send + Sync {
    /// Role files from lowest to highest priority layer.
    fn role_sources(&self) -> Result<Vec<RoleSource>, RoleCatalogError>;
    fn session_settings_template(&self) -> Result<String, RoleCatalogError>;
}
