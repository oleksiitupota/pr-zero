//! Finds the user's tools: a GUI-launched app does not inherit the login shell's PATH.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::process::Command;

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
/// Shell startup files may print their own text; the markers isolate the value.
const MARKER: &str = "__PR_ZERO_PATH__";

/// PATH as the user's login shell sees it; none on failure or on Windows.
pub async fn login_shell_path() -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())?;
    let script = format!("printf '{MARKER}%s{MARKER}' \"$PATH\"");
    let mut command = Command::new(shell);
    command.args(["-lic", &script]).kill_on_drop(true);
    let output = tokio::time::timeout(PROBE_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    extract(&String::from_utf8_lossy(&output.stdout))
}

fn extract(output: &str) -> Option<String> {
    let start = output.find(MARKER)? + MARKER.len();
    let length = output[start..].find(MARKER)?;
    Some(output[start..start + length].to_owned()).filter(|path| !path.is_empty())
}

/// The first line a tool prints for `--version`; none when it cannot be run.
pub async fn tool_version(tool: &Path, path_env: Option<&str>) -> Option<String> {
    let mut command = Command::new(tool);
    command
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    if let Some(path_env) = path_env {
        command.env("PATH", path_env);
    }
    let output = tokio::time::timeout(VERSION_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    (output.status.success() && !line.is_empty()).then(|| line.to_owned())
}

/// The first executable with this name on the given PATH.
pub fn find_tool(name: &str, path_env: &str) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ""]
    } else {
        &[""]
    };
    std::env::split_paths(path_env)
        .flat_map(|dir| {
            names
                .iter()
                .map(move |suffix| dir.join(format!("{name}{suffix}")))
        })
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_the_value_between_markers() {
        let noisy = format!("Welcome!\n{MARKER}/opt/bin:/usr/bin{MARKER}\nbye");
        assert_eq!(extract(&noisy).as_deref(), Some("/opt/bin:/usr/bin"));
        assert_eq!(extract("no markers"), None);
        assert_eq!(extract(&format!("{MARKER}{MARKER}")), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reads_the_version_line_of_a_tool() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let tool = dir.path().join("mytool");
        std::fs::write(
            &tool,
            "#!/bin/sh\necho 'mytool 1.2.3'\necho 'second line'\n",
        )
        .expect("write");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(
            tool_version(&tool, None).await.as_deref(),
            Some("mytool 1.2.3")
        );
        assert_eq!(tool_version(&dir.path().join("missing"), None).await, None);
    }

    #[cfg(unix)]
    #[test]
    fn finds_executables_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let (tool, data) = (dir.path().join("mytool"), dir.path().join("notes"));
        std::fs::write(&tool, "#!/bin/sh\n").expect("write");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        std::fs::write(&data, "text").expect("write");
        let path_env = format!("/nonexistent:{}", dir.path().display());
        assert_eq!(find_tool("mytool", &path_env), Some(tool));
        assert_eq!(find_tool("notes", &path_env), None);
        assert_eq!(find_tool("missing", &path_env), None);
    }
}
