//! macOS: a launch script opened with Terminal. Needs no Automation permission.

use pr_zero_core::domain::run::Launch;
#[cfg(target_os = "macos")]
use pr_zero_core::ports::terminal::{TerminalError, TerminalLauncher};

use crate::adapters::quoting::sh_quote;

#[cfg(target_os = "macos")]
const SCRIPT_NAME: &str = "run.command";

/// The command runs through the user's login shell, so their PATH and proxy settings apply.
// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn script(launch: &Launch) -> String {
    let mut words = vec![sh_quote(&launch.program)];
    words.extend(launch.args.iter().map(|arg| sh_quote(arg)));
    format!(
        "#!/bin/sh\ncd {cwd} || exit 1\nexec \"${{SHELL:-/bin/zsh}}\" -lic 'exec \"$@\"' pr-zero {command}\n",
        cwd = sh_quote(&launch.cwd.to_string_lossy()),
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
            "#!/bin/sh\ncd '/Users/me/.pr-zero/workspace' || exit 1\n\
             exec \"${SHELL:-/bin/zsh}\" -lic 'exec \"$@\"' pr-zero 'claude' '--permission-mode' 'dontAsk' 'Read it.'\n"
        );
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
