#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("store: {0}")]
pub struct StoreError(pub String);

/// Small JSON documents by key; typing happens in the use cases.
pub trait Store: Send + Sync {
    fn load(&self, key: &str) -> Result<Option<String>, StoreError>;
    /// Must be atomic: a crash leaves either the old or the new document.
    fn save(&self, key: &str, json: &str) -> Result<(), StoreError>;
}
