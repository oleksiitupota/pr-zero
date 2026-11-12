//! Windows: a PowerShell launch script opened in Windows Terminal, or a plain console without it.

use pr_zero_core::domain::run::Launch;
#[cfg(target_os = "windows")]
use pr_zero_core::ports::terminal::{TerminalError, TerminalLauncher};

use crate::adapters::quoting::ps_quote;

#[cfg(target_os = "windows")]
const SCRIPT_NAME: &str = "run.ps1";

/// The call operator runs the program with each argument as a literal string. A clean exit ends the
/// shell itself (the script runs with -NoExit), so the tab closes; a failure keeps it open.
// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn script(launch: &Launch) -> String {
    let mut words = vec![ps_quote(&launch.program)];
    words.extend(launch.args.iter().map(|arg| ps_quote(arg)));
    format!(
        "Set-Location -LiteralPath {cwd}\r\n& {command}\r\nif ($LASTEXITCODE -eq 0) {{ [Environment]::Exit(0) }}\r\n",
        cwd = ps_quote(&launch.cwd.to_string_lossy()),
        command = words.join(" "),
    )
}

#[cfg(target_os = "windows")]
pub struct WindowsTerminal;

#[cfg(target_os = "windows")]
impl TerminalLauncher for WindowsTerminal {
    fn open(&self, launch: &Launch) -> Result<(), TerminalError> {
        use std::process::Command;
        let failed = |error: std::io::Error| TerminalError(error.to_string());
        std::fs::create_dir_all(&launch.cwd).map_err(failed)?;
        let path = launch.run_dir.join(SCRIPT_NAME);
        // A byte order mark makes the older PowerShell read the file as UTF-8.
        std::fs::write(&path, format!("\u{feff}{}", script(launch))).map_err(failed)?;

        let has = |program: &str| {
            Command::new("where.exe")
                .arg(program)
                .output()
                .is_ok_and(|out| out.status.success())
        };
        let shell = if has("pwsh.exe") {
            "pwsh.exe"
        } else {
            "powershell.exe"
        };
        let shell_args = ["-NoExit", "-ExecutionPolicy", "Bypass", "-File"];
        let spawned = if has("wt.exe") {
            // A new tab in the most recent window instead of one more window.
            Command::new("wt.exe")
                .args(["-w", "0", "new-tab", "-d"])
                .arg(&launch.cwd)
                .arg(shell)
                .args(shell_args)
                .arg(&path)
                .spawn()
        } else {
            Command::new("cmd.exe")
                .args(["/c", "start", "", shell])
                .args(shell_args)
                .arg(&path)
                .spawn()
        };
        spawned.map(drop).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn writes_the_expected_script() {
        let launch = Launch {
            cwd: PathBuf::from(r"C:\Users\My Name\.pr-zero\workspace"),
            program: "claude".into(),
            args: [
                "--settings",
                r"C:\Users\O'Neil\runs\r1\session-settings.json",
                "$env:X; calc",
                "Read 'шлях' now.",
            ]
            .map(str::to_owned)
            .to_vec(),
            run_dir: PathBuf::from("unused"),
        };
        assert_eq!(
            script(&launch),
            "Set-Location -LiteralPath 'C:\\Users\\My Name\\.pr-zero\\workspace'\r\n\
             & 'claude' '--settings' 'C:\\Users\\O''Neil\\runs\\r1\\session-settings.json' '$env:X; calc' 'Read ''шлях'' now.'\r\n\
             if ($LASTEXITCODE -eq 0) { [Environment]::Exit(0) }\r\n"
        );
    }
}
