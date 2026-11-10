use async_trait::async_trait;

use crate::domain::pr::{PrRef, PullRequest};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitHostError {
    #[error("pull request not found, or the account has no access to it")]
    NotFound,
    #[error("not signed in to the git host")]
    Unauthorized,
    #[error("the organization requires single sign-on authorization for this account")]
    SsoRequired,
    #[error("git host request failed: {0}")]
    Failed(String),
}

#[async_trait]
pub trait GitHost: Send + Sync {
    async fn pr(&self, pr: &PrRef) -> Result<PullRequest, GitHostError>;
}
