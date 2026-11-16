//! Windows: a PowerShell launch script opened in Windows Terminal, or a plain console without it.

use pr_zero_core::domain::run::Launch;
use pr_zero_core::domain::run_folder::CLOSE_FILE;
#[cfg(target_os = "windows")]
use pr_zero_core::ports::terminal::{TerminalError, TerminalLauncher};

use crate::adapters::quoting::ps_quote;

#[cfg(target_os = "windows")]
const SCRIPT_NAME: &str = "run.ps1";

/// Waits for the app's marker, then ends everything the shell started except this job itself.
const WATCHER: &str = "param($shell, $marker)\r\n\
  while (-not (Test-Path -LiteralPath $marker)) { Start-Sleep -Seconds 2 }\r\n\
  Get-CimInstance Win32_Process -Filter \"ParentProcessId=$shell\" |\r\n\
    Where-Object { $_.ProcessId -ne $PID -and $_.Name -ne 'conhost.exe' } |\r\n\
    ForEach-Object { taskkill.exe /T /F /PID $_.ProcessId }";

/// The call operator passes each argument as a literal string. Ending the shell itself closes the tab
/// (the script runs with -NoExit); a failure keeps it open. The watcher ends an agent that stays on.
// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn script(launch: &Launch) -> String {
    let mut words = vec![ps_quote(&launch.program)];
    words.extend(launch.args.iter().map(|arg| ps_quote(arg)));
    format!(
        "Set-Location -LiteralPath {cwd}\r\n\
         $marker = {marker}\r\n\
         $watcher = Start-Job -ArgumentList $PID, $marker -ScriptBlock {{\r\n{WATCHER}\r\n}}\r\n\
         & {command}\r\n\
         $status = $LASTEXITCODE\r\n\
         Remove-Job -Job $watcher -Force\r\n\
         if ($status -eq 0 -or (Test-Path -LiteralPath $marker)) {{ [Environment]::Exit(0) }}\r\n",
        cwd = ps_quote(&launch.cwd.to_string_lossy()),
        marker = ps_quote(&launch.run_dir.join(CLOSE_FILE).to_string_lossy()),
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
            run_dir: PathBuf::from("O'Neil"),
        };
        let marker = PathBuf::from("O'Neil").join(CLOSE_FILE);
        assert_eq!(
            script(&launch),
            format!(
                "Set-Location -LiteralPath 'C:\\Users\\My Name\\.pr-zero\\workspace'\r\n\
                 $marker = {marker}\r\n\
                 $watcher = Start-Job -ArgumentList $PID, $marker -ScriptBlock {{\r\n{WATCHER}\r\n}}\r\n\
                 & 'claude' '--settings' 'C:\\Users\\O''Neil\\runs\\r1\\session-settings.json' '$env:X; calc' 'Read ''шлях'' now.'\r\n\
                 $status = $LASTEXITCODE\r\n\
                 Remove-Job -Job $watcher -Force\r\n\
                 if ($status -eq 0 -or (Test-Path -LiteralPath $marker)) {{ [Environment]::Exit(0) }}\r\n",
                marker = ps_quote(&marker.to_string_lossy()),
            )
        );
    }
}
