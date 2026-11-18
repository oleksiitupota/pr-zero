//! Implementations of the core's ports. Wired only in the composition root.

pub mod clock;
pub mod editor;
pub mod git_cli;
pub mod github;
pub mod jira_cli;
pub mod json_store;
pub mod notifier;
#[cfg(target_os = "macos")]
pub mod notifier_macos;
pub mod quoting;
pub mod role_catalog;
pub mod run_files;
pub mod run_ids;
pub mod shell_env;
pub mod terminal;
pub mod watcher;
