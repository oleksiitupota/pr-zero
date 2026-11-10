//! Tunables in one place; call sites never hardcode these numbers.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// A PR is "large" above this many changed lines, counting core and wiring files only.
    pub large_pr_lines: u32,
    /// A PR is "large" above this many core and wiring files.
    pub large_pr_files: u32,
    pub max_title_chars: usize,
    pub max_description_chars: usize,
    /// Diff lines shown above and below a finding.
    pub snippet_context_lines: u32,
    /// A git command that runs longer is stopped (it must never wait for a password).
    pub git_timeout_secs: u64,
    /// Retries when another git process holds the repository lock.
    pub git_lock_retries: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            large_pr_lines: 400,
            large_pr_files: 12,
            max_title_chars: 120,
            max_description_chars: 4000,
            snippet_context_lines: 3,
            git_timeout_secs: 120,
            git_lock_retries: 3,
        }
    }
}
