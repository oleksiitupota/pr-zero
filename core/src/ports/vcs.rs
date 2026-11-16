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
    /// Tip of the base branch: roles and rules are read here, never from the head.
    pub base: Sha,
    pub merge_base: Sha,
}

/// A text file read from a commit, without checking anything out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFile {
    pub name: String,
    pub text: String,
}

/// A git repository found on disk, with where its origin points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundClone {
    pub path: String,
    pub origin: String,
}

#[async_trait]
pub trait Vcs: Send + Sync {
    /// Repositories below a folder, without descending into them.
    async fn find_clones(&self, root: &Path) -> Result<Vec<FoundClone>, VcsError>;
    async fn fetch_pr(
        &self,
        clone: &Path,
        pr: &PrRef,
        base_ref: &str,
    ) -> Result<FetchedPr, VcsError>;
    /// False when the commit is not in the clone, as after a force-push dropped it.
    async fn has_commit(&self, clone: &Path, sha: &Sha) -> Result<bool, VcsError>;
    async fn add_worktree(&self, clone: &Path, at: &Sha, path: &Path) -> Result<(), VcsError>;
    /// Raw unified diff; parsing belongs to the domain.
    async fn diff(&self, clone: &Path, from: &Sha, to: &Sha) -> Result<String, VcsError>;
    /// Markdown files directly inside a folder at a commit; a missing folder gives none.
    async fn read_dir_at(
        &self,
        clone: &Path,
        at: &Sha,
        dir: &str,
    ) -> Result<Vec<RepoFile>, VcsError>;
    /// Names of the folders directly inside a folder at a commit; empty when it is missing.
    async fn list_dirs_at(
        &self,
        clone: &Path,
        at: &Sha,
        dir: &str,
    ) -> Result<Vec<String>, VcsError>;
    /// One small text file at a commit; none when it is missing, a link, or too large.
    async fn read_file_at(
        &self,
        clone: &Path,
        at: &Sha,
        path: &str,
    ) -> Result<Option<String>, VcsError>;
    async fn remove_worktree(&self, clone: &Path, path: &Path) -> Result<(), VcsError>;
}
