//! Jira tickets through the user's own Atlassian CLI. The app only reads, never logs in, and never
//! sees the Jira token: the CLI keeps its own login.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use pr_zero_core::domain::config::Config;
use pr_zero_core::domain::related::TicketKey;
use pr_zero_core::ports::ticket_source::{TicketError, TicketSource};
use tokio::process::Command;

use super::shell_env;

const TOOL: &str = "acli";

pub struct JiraCli {
    path_env: Option<String>,
    timeout: Duration,
}

impl JiraCli {
    pub fn new(path_env: Option<String>, config: &Config) -> Self {
        Self {
            path_env,
            timeout: Duration::from_secs(config.ticket_timeout_secs),
        }
    }

    /// Looked up on every read, so a tool installed after the app started is found.
    fn tool(&self) -> Option<PathBuf> {
        shell_env::find_tool(TOOL, self.path_env.as_deref()?)
    }

    async fn read(&self, tool: PathBuf, key: &TicketKey) -> Result<Option<String>, TicketError> {
        let mut command = Command::new(tool);
        command
            .args(view_args(key))
            // The tool could otherwise wait for a login prompt or color its text.
            .stdin(std::process::Stdio::null())
            .env("NO_COLOR", "1")
            .kill_on_drop(true);
        if let Some(path_env) = &self.path_env {
            command.env("PATH", path_env);
        }
        let output = match tokio::time::timeout(self.timeout, command.output()).await {
            Err(_) => return Err(TicketError::TimedOut),
            Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Ok(Err(error)) => return Err(TicketError::Failed(error.kind().to_string())),
            Ok(Ok(output)) => output,
        };
        // Its error text may quote the ticket, so only the exit status is kept.
        if !output.status.success() {
            return Err(TicketError::Failed(output.status.to_string()));
        }
        Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
    }
}

/// One read-only view command; the key is already known to be a ticket key.
fn view_args(key: &TicketKey) -> Vec<String> {
    [
        "jira",
        "workitem",
        "view",
        key.as_str(),
        "--fields",
        "summary,description,comment",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[async_trait]
impl TicketSource for JiraCli {
    async fn ticket(&self, key: &TicketKey) -> Result<Option<String>, TicketError> {
        let Some(tool) = self.tool() else {
            return Ok(None);
        };
        let result = self.read(tool, key).await;
        // Logs carry the outcome only, never the ticket's text.
        match &result {
            Ok(Some(_)) => tracing::info!("ticket read"),
            Ok(None) => tracing::info!("ticket tool not found"),
            Err(error) => tracing::warn!("ticket not read: {error}"),
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> TicketKey {
        pr_zero_core::domain::related::ticket_key(text, "").expect("a key")
    }

    #[test]
    fn the_view_command_is_exactly_these_args() {
        assert_eq!(
            view_args(&key("PROJ-45")),
            vec![
                "jira",
                "workitem",
                "view",
                "PROJ-45",
                "--fields",
                "summary,description,comment"
            ]
        );
    }

    #[tokio::test]
    async fn no_tool_on_the_path_is_no_ticket() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path_env = Some(dir.path().display().to_string());
        for cli in [
            JiraCli::new(path_env, &Config::default()),
            JiraCli::new(None, &Config::default()),
        ] {
            assert_eq!(cli.ticket(&key("PROJ-45")).await, Ok(None));
        }
    }

    #[cfg(unix)]
    fn cli_with(script: &str, timeout_secs: u64) -> (tempfile::TempDir, JiraCli) {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let tool = dir.path().join(TOOL);
        std::fs::write(&tool, format!("#!/bin/sh\n{script}\n")).expect("write");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let path_env = format!("{}:/bin:/usr/bin", dir.path().display());
        let config = Config {
            ticket_timeout_secs: timeout_secs,
            ..Config::default()
        };
        (dir, JiraCli::new(Some(path_env), &config))
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reads_what_the_tool_prints_for_the_ticket() {
        let (_dir, cli) = cli_with("echo \"$@\"", 5);
        let text = cli.ticket(&key("PROJ-45")).await.expect("read");
        assert_eq!(
            text.as_deref(),
            Some("jira workitem view PROJ-45 --fields summary,description,comment\n")
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failing_tool_is_an_error_without_its_text() {
        let (_dir, cli) = cli_with("echo 'PROJ-45 secret' >&2; exit 1", 5);
        let error = cli.ticket(&key("PROJ-45")).await.expect_err("failed");
        assert!(matches!(&error, TicketError::Failed(_)), "{error:?}");
        assert!(!error.to_string().contains("secret"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_tool_that_hangs_is_stopped() {
        let (_dir, cli) = cli_with("sleep 30", 1);
        let started = std::time::Instant::now();
        let error = cli.ticket(&key("PROJ-45")).await.expect_err("timed out");
        assert_eq!(error, TicketError::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
