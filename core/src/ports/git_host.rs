use async_trait::async_trait;

use crate::domain::compose::OutgoingReview;
use crate::domain::discussion::Discussion;
use crate::domain::inbox::{InboxSnapshot, PrDetails, ReviewRecord};
use crate::domain::pr::{PrRef, PullRequest, Sha};
use crate::domain::related::{SiblingPr, TicketKey};
use crate::domain::rereview::PreviousThread;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitHostError {
    #[error("pull request not found, or the account has no access to it")]
    NotFound,
    #[error("not signed in to the git host")]
    Unauthorized,
    #[error("the organization requires single sign-on authorization for this account")]
    SsoRequired {
        /// The organization to authorize, when the request was about one repository.
        organization: Option<String>,
    },
    /// The host understood the review but refused it, typically for a comment on a line it cannot place.
    #[error("the git host rejected the review: {0}")]
    Rejected(String),
    #[error("git host request failed: {0}")]
    Failed(String),
}

/// Which review requests count as "for me".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxScope {
    /// Also requests addressed to a team I belong to.
    pub include_team_requests: bool,
    /// Only these owners or "owner/repo"; empty means everything.
    pub only: Vec<String>,
    /// The UTC day from which merged and closed pull requests are still listed.
    pub closed_since: String,
}

/// A review that exists on the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostedReview {
    pub url: String,
    pub body: String,
}

#[async_trait]
pub trait GitHost: Send + Sync {
    /// The login of the signed-in account.
    async fn viewer(&self) -> Result<String, GitHostError>;
    /// The pull requests waiting for my review, reviewed by me, and written by me.
    async fn inbox(&self, scope: &InboxScope) -> Result<InboxSnapshot, GitHostError>;
    /// Files and recent commits of several pull requests in one request; a missing one is left out.
    async fn pr_details(&self, prs: &[PrRef]) -> Result<Vec<(PrRef, PrDetails)>, GitHostError>;
    async fn pr(&self, pr: &PrRef) -> Result<PullRequest, GitHostError>;
    /// All of the viewer's reviews of a pull request, oldest first.
    async fn my_reviews(&self, pr: &PrRef) -> Result<Vec<ReviewRecord>, GitHostError>;
    /// The review threads the viewer started, as they are now.
    async fn my_review_threads(&self, pr: &PrRef) -> Result<Vec<PreviousThread>, GitHostError>;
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
    /// Pull requests of one owner that the host's search finds for a ticket key; matches are loose.
    async fn search_prs(
        &self,
        owner: &str,
        key: &TicketKey,
    ) -> Result<Vec<SiblingPr>, GitHostError>;
    /// The raw unified diff of a pull request, as the host renders it.
    async fn pr_diff(&self, pr: &PrRef) -> Result<String, GitHostError>;
    /// Every review thread with its replies, the comments on the pull request and the review texts.
    async fn discussion(&self, pr: &PrRef) -> Result<Discussion, GitHostError>;
}
