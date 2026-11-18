use async_trait::async_trait;

use crate::domain::related::TicketKey;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TicketError {
    #[error("the issue tracker tool did not answer in time")]
    TimedOut,
    #[error("the issue tracker tool failed: {0}")]
    Failed(String),
}

/// Reads tickets from the issue tracker; only ever reads.
#[async_trait]
pub trait TicketSource: Send + Sync {
    /// The ticket as plain text; none when the tracker tool is not installed.
    async fn ticket(&self, key: &TicketKey) -> Result<Option<String>, TicketError>;
}
