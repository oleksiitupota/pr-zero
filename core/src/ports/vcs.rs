use std::path::Path;

use async_trait::async_trait;

use crate::domain::pr::{PrRef, Sha};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VcsError {
    #[error("the branch name cannot be passed to git safely")]
    UnsafeRef,
    #[error("git timed out")]
    Timeout,
    #[error("git failed: {0}")]
    Failed(String),
}

/// The fetched commits of a pull request, in refs owned by the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedPr {
    pub head: Sha,
    pub merge_base: Sha,
}

#[async_trait]
pub trait Vcs: Send + Sync {
    async fn fetch_pr(
        &self,
        clone: &Path,
        pr: &PrRef,
        base_ref: &str,
    ) -> Result<FetchedPr, VcsError>;
    async fn add_worktree(&self, clone: &Path, at: &Sha, path: &Path) -> Result<(), VcsError>;
    /// Raw unified diff; parsing belongs to the domain.
    async fn diff(&self, clone: &Path, from: &Sha, to: &Sha) -> Result<String, VcsError>;
    async fn remove_worktree(&self, clone: &Path, path: &Path) -> Result<(), VcsError>;
}
