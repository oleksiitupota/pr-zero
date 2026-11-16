//! macOS: a launch script opened with Terminal. Needs no Automation permission.

use pr_zero_core::domain::run::Launch;
use pr_zero_core::domain::run_folder::CLOSE_FILE;
#[cfg(target_os = "macos")]
use pr_zero_core::ports::terminal::{TerminalError, TerminalLauncher};

use crate::adapters::quoting::sh_quote;

#[cfg(target_os = "macos")]
const SCRIPT_NAME: &str = "run.command";

/// The window closes itself, but only when it holds no other tabs: Terminal cannot close a single
/// tab from a script. A window that cannot be asked about (it has no tabs) is skipped.
const CLOSE_OWN_WINDOW: &str = r#"tty=$(tty) || exit 0
nohup osascript - "$tty" >/dev/null 2>&1 <<'OSA' &
on run argv
  delay 1
  tell application "Terminal"
    repeat with w in windows
      try
        if (count of tabs of w) is 1 and tty of tab 1 of w is (item 1 of argv) then
          close w
          return
        end if
      end try
    end repeat
  end tell
end run
OSA
"#;

/// Runs through the user's login shell (their PATH and proxy settings); the trap leaves Ctrl+C to the
/// agent. The agent never leaves by itself, so a watcher ends it once the app leaves the marker.
// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn script(launch: &Launch) -> String {
    let mut words = vec![sh_quote(&launch.program)];
    words.extend(launch.args.iter().map(|arg| sh_quote(arg)));
    // The watcher first waits a moment: the agent must be running before it can be ended.
    format!(
        "#!/bin/sh\ncd {cwd} || exit 1\ntrap : INT\n\
         (sleep 1 && {{ while [ ! -e {marker} ]; do sleep 2 || exit; done; pkill -TERM -P $$; }}) >/dev/null 2>&1 &\nwatcher=$!\n\
         \"${{SHELL:-/bin/zsh}}\" -lic 'exec \"$@\"' pr-zero {command}\nstatus=$?\n\
         pkill -P \"$watcher\" 2>/dev/null; kill \"$watcher\" 2>/dev/null\n\
         [ \"$status\" -eq 0 ] || [ -e {marker} ] || exit \"$status\"\n{CLOSE_OWN_WINDOW}",
        cwd = sh_quote(&launch.cwd.to_string_lossy()),
        marker = sh_quote(&launch.run_dir.join(CLOSE_FILE).to_string_lossy()),
        command = words.join(" "),
    )
}

#[cfg(target_os = "macos")]
pub struct MacTerminal;

#[cfg(target_os = "macos")]
impl TerminalLauncher for MacTerminal {
    fn open(&self, launch: &Launch) -> Result<(), TerminalError> {
        use std::os::unix::fs::PermissionsExt;
        let failed = |error: std::io::Error| TerminalError(error.to_string());
        std::fs::create_dir_all(&launch.cwd).map_err(failed)?;
        let path = launch.run_dir.join(SCRIPT_NAME);
        std::fs::write(&path, script(launch)).map_err(failed)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).map_err(failed)?;
        let status = std::process::Command::new("/usr/bin/open")
            .args(["-a", "Terminal"])
            .arg(&path)
            .status()
            .map_err(failed)?;
        if !status.success() {
            return Err(TerminalError(format!("`open` exited with {status}")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn launch(cwd: &str, args: &[&str]) -> Launch {
        Launch {
            cwd: PathBuf::from(cwd),
            program: "claude".into(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            run_dir: PathBuf::from("/unused"),
        }
    }

    #[test]
    fn writes_the_expected_script() {
        let text = script(&launch(
            "/Users/me/.pr-zero/workspace",
            &["--permission-mode", "dontAsk", "Read it."],
        ));
        assert_eq!(
            text,
            format!(
                "#!/bin/sh\ncd '/Users/me/.pr-zero/workspace' || exit 1\ntrap : INT\n\
                 (sleep 1 && {{ while [ ! -e '/unused/CLOSE' ]; do sleep 2 || exit; done; pkill -TERM -P $$; }}) >/dev/null 2>&1 &\n\
                 watcher=$!\n\
                 \"${{SHELL:-/bin/zsh}}\" -lic 'exec \"$@\"' pr-zero 'claude' '--permission-mode' 'dontAsk' 'Read it.'\n\
                 status=$?\n\
                 pkill -P \"$watcher\" 2>/dev/null; kill \"$watcher\" 2>/dev/null\n\
                 [ \"$status\" -eq 0 ] || [ -e '/unused/CLOSE' ] || exit \"$status\"\n\
                 {CLOSE_OWN_WINDOW}"
            )
        );
    }

    /// A failed agent ends the script with its own status, before the window would be closed.
    #[cfg(unix)]
    #[test]
    fn a_failed_agent_keeps_its_exit_status() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let mut command = launch(&dir.path().to_string_lossy(), &["-c", "exit 3"]);
        command.program = "sh".into();
        let path = dir.path().join("run.command");
        std::fs::write(&path, script(&command)).expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        let status = std::process::Command::new(&path)
            .env("SHELL", "/bin/sh")
            .status()
            .expect("script runs");
        assert_eq!(status.code(), Some(3));
    }

    /// The agent never leaves on its own; the marker ends it and the script goes on to close the window.
    #[cfg(unix)]
    #[test]
    fn the_close_marker_ends_a_waiting_agent() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let mut command = launch(&dir.path().to_string_lossy(), &["600"]);
        command.program = "sleep".into();
        command.run_dir = dir.path().join("run 'one'");
        std::fs::create_dir_all(&command.run_dir).expect("mkdir");
        let path = dir.path().join("run.command");
        std::fs::write(&path, script(&command)).expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        let mut child = std::process::Command::new(&path)
            .env("SHELL", "/bin/sh")
            .stdin(std::process::Stdio::null())
            .spawn()
            .expect("script starts");
        std::fs::write(command.run_dir.join(CLOSE_FILE), "").expect("marker");
        let status = child.wait().expect("script ends");
        assert_eq!(status.code(), Some(0), "ended on request, not as a failure");
    }

    /// Runs the script with a stand-in shell and checks every argument arrives unchanged.
    #[cfg(unix)]
    #[test]
    fn awkward_arguments_survive_a_real_shell() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let cwd = dir.path().join("робоча папка з 'лапкою'");
        std::fs::create_dir_all(&cwd).expect("mkdir");
        let args = [
            "it's",
            r#"say "hi""#,
            "$HOME",
            "a; touch pwned",
            "`touch pwned`",
            "$(touch pwned)",
            "Read /шлях з пробілом/prompt.md and follow it exactly.",
        ];
        let mut command = launch(&cwd.to_string_lossy(), &args);
        // The stand-in program prints its arguments one per line.
        command.program = "printf".into();
        command.args.insert(0, "%s\\n".into());

        let path = dir.path().join("run.command");
        std::fs::write(&path, script(&command)).expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        let output = std::process::Command::new(&path)
            .env("SHELL", "/bin/sh")
            .output()
            .expect("script runs");

        let printed = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(
            lines,
            args,
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !cwd.join("pwned").exists(),
            "nothing inside an argument was executed"
        );
    }
}
