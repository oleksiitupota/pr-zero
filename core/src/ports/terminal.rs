use crate::domain::run::Launch;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("could not open a terminal: {0}")]
pub struct TerminalError(pub String);

/// Opens an interactive terminal the user sees; never reads from it or writes to it.
pub trait TerminalLauncher: Send + Sync {
    fn open(&self, launch: &Launch) -> Result<(), TerminalError>;
}
