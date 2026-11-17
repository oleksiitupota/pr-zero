//! The part of the launch script shared by the systems with a POSIX shell.

use pr_zero_core::domain::run::Launch;
use pr_zero_core::domain::run_folder::CLOSE_FILE;

use crate::adapters::quoting::sh_quote;

/// The shell word for the file the app leaves when the session should end.
pub fn marker(launch: &Launch) -> String {
    sh_quote(&launch.run_dir.join(CLOSE_FILE).to_string_lossy())
}

/// Runs through the user's login shell (their PATH and proxy settings); the trap leaves Ctrl+C to the
/// agent. The agent never leaves by itself, so a watcher ends it once the app leaves the marker.
/// What follows decides what a failure and a clean end do to the window.
pub fn run_agent(launch: &Launch, fallback_shell: &str) -> String {
    let mut words = vec![sh_quote(&launch.program)];
    words.extend(launch.args.iter().map(|arg| sh_quote(arg)));
    // The watcher first waits a moment: the agent must be running before it can be ended.
    format!(
        "#!/bin/sh\ncd {cwd} || exit 1\ntrap : INT\n\
         (sleep 1 && {{ while [ ! -e {marker} ]; do sleep 2 || exit; done; pkill -TERM -P $$; }}) >/dev/null 2>&1 &\nwatcher=$!\n\
         \"${{SHELL:-{fallback_shell}}}\" -lic 'exec \"$@\"' pr-zero {command}\nstatus=$?\n\
         pkill -P \"$watcher\" 2>/dev/null; kill \"$watcher\" 2>/dev/null\n",
        cwd = sh_quote(&launch.cwd.to_string_lossy()),
        marker = marker(launch),
        command = words.join(" "),
    )
}
