use std::path::Path;

use async_trait::async_trait;

use crate::domain::settings::EditorChoice;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditorError {
    #[error("the folder is no longer on disk")]
    FolderMissing,
    #[error("the editor was not found")]
    NotFound,
    #[error("the editor could not be started: {0}")]
    Failed(String),
}

/// Starts the user's own code editor on a folder; the app never talks to it afterwards.
#[async_trait]
pub trait EditorLauncher: Send + Sync {
    /// Well-known editors found on this machine, in the order they are offered.
    async fn installed(&self) -> Vec<EditorChoice>;
    /// The command is a name to look up or a full path; the folder is its only argument.
    async fn open(&self, command: &str, folder: &Path) -> Result<(), EditorError>;
}
