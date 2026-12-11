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
    /// A quick review is suggested up to this many changed lines in core files.
    pub quick_max_core_lines: u32,
    /// A deep review is suggested from this many security-sensitive files.
    pub deep_min_security_matches: u32,
    /// Roles a standard review preselects besides the general one.
    pub standard_extra_roles: usize,
    /// Role and rule files read from the base branch: how many, and how large each may be.
    pub max_repo_files: usize,
    pub max_repo_file_bytes: usize,
    /// How many announced events are remembered, so each is announced once.
    pub max_notified_events: usize,
    /// The fastest the inbox may be polled, whatever the settings say.
    pub min_poll_interval_secs: u64,
    /// A run still "running" after this long is given up on.
    pub run_timeout_mins: u32,
    /// Finished runs, with their folders and checkouts, are removed after this many days.
    pub retention_days: u32,
    /// Merged and closed pull requests stay in the overview for this many days.
    pub recently_closed_days: u32,
    /// A pull request waiting for my review is stale after this many days without a change.
    pub stale_after_days: u32,
    /// Pull requests whose details are asked for in one request.
    pub details_batch: usize,
    /// How deep below the chosen folder local clones are looked for, and how many folders at most.
    pub clone_search_depth: u32,
    pub clone_search_max_dirs: usize,
    /// Pull requests listed in the tray menu.
    pub tray_menu_prs: usize,
    /// Longest label of a pull request in the tray menu, in characters.
    pub tray_label_chars: usize,
    /// Inbox refreshes after publishing a review, in seconds from the publish; the host's search
    /// lags behind, so one immediate poll can still list the pull request.
    pub refresh_after_post_secs: Vec<u64>,
    /// The largest finding count the progress display believes; the file is untrusted.
    pub max_progress_findings: u32,
    /// The longest text of the user's own instructions that is kept.
    pub max_instructions_chars: usize,
    /// Review presets of the user's own: how many, and how long a name may be.
    pub max_presets: usize,
    pub max_preset_name_chars: usize,
    /// How many serious findings get a skeptic each; one subagent per finding costs the user's quota.
    pub max_checked_findings: u32,
    /// The longest reason for a refuted finding that is shown.
    pub max_refuted_reason_chars: usize,
    /// How many severity levels a set may have, and how long a level's name and description may be.
    pub min_severity_levels: usize,
    pub max_severity_levels: usize,
    pub max_severity_name_chars: usize,
    pub max_severity_description_chars: usize,
    /// How much of the base branch's own changes to the pull request's files the agent gets.
    pub max_base_changes_chars: usize,
    /// Pull requests of the same ticket given as context, and how much of each one's diff.
    pub max_sibling_prs: usize,
    pub max_sibling_patch_chars: usize,
    /// How much of the pull request's discussion on the host the agent gets.
    pub max_discussion_chars: usize,
    /// The longest MCP server name and address the Jira settings accept.
    pub max_mcp_server_name_chars: usize,
    pub max_mcp_server_url_chars: usize,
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
            quick_max_core_lines: 200,
            deep_min_security_matches: 2,
            standard_extra_roles: 2,
            max_repo_files: 50,
            max_repo_file_bytes: 64 * 1024,
            max_notified_events: 2000,
            min_poll_interval_secs: 60,
            run_timeout_mins: 120,
            retention_days: 7,
            recently_closed_days: 14,
            stale_after_days: 2,
            details_batch: 20,
            clone_search_depth: 2,
            clone_search_max_dirs: 2000,
            tray_menu_prs: 5,
            tray_label_chars: 60,
            refresh_after_post_secs: vec![0, 5, 20],
            max_progress_findings: 500,
            max_instructions_chars: 4000,
            max_presets: 12,
            max_preset_name_chars: 40,
            max_checked_findings: 15,
            max_refuted_reason_chars: 400,
            min_severity_levels: 2,
            max_severity_levels: 8,
            max_severity_name_chars: 40,
            max_severity_description_chars: 400,
            max_base_changes_chars: 30_000,
            max_sibling_prs: 3,
            max_sibling_patch_chars: 20_000,
            max_discussion_chars: 30_000,
            max_mcp_server_name_chars: 64,
            max_mcp_server_url_chars: 2048,
        }
    }
}
