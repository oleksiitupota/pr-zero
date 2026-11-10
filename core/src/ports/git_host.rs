use async_trait::async_trait;

use crate::domain::compose::OutgoingReview;
use crate::domain::pr::{PrRef, PullRequest, Sha};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitHostError {
    #[error("pull request not found, or the account has no access to it")]
    NotFound,
    #[error("not signed in to the git host")]
    Unauthorized,
    #[error("the organization requires single sign-on authorization for this account")]
    SsoRequired,
    /// The host understood the review but refused it, typically for a comment on a line it cannot place.
    #[error("the git host rejected the review: {0}")]
    Rejected(String),
    #[error("git host request failed: {0}")]
    Failed(String),
}

/// A review that exists on the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostedReview {
    pub url: String,
    pub body: String,
}

#[async_trait]
pub trait GitHost: Send + Sync {
    async fn pr(&self, pr: &PrRef) -> Result<PullRequest, GitHostError>;
    /// The viewer's submitted reviews on one commit; used to avoid publishing the same review twice.
    async fn my_reviews_on(
        &self,
        pr: &PrRef,
        commit: &Sha,
    ) -> Result<Vec<PostedReview>, GitHostError>;
    async fn post_review(
        &self,
        pr: &PrRef,
        review: &OutgoingReview,
    ) -> Result<PostedReview, GitHostError>;
}
