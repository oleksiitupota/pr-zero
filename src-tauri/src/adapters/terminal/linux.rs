//! Linux: a launch script run by the user's terminal emulator. There is no standard one, so the
//! user's own choice comes first and a short list of common ones after it.

use std::path::{Path, PathBuf};

use pr_zero_core::domain::run::Launch;
#[cfg(target_os = "linux")]
use pr_zero_core::ports::terminal::{TerminalError, TerminalLauncher};

use crate::adapters::terminal::posix;

#[cfg(target_os = "linux")]
const SCRIPT_NAME: &str = "run.sh";
/// The shell every distribution has, for a session without one of its own.
const FALLBACK_SHELL: &str = "/bin/sh";
/// Where a user names their terminal emulator, by convention.
#[cfg(target_os = "linux")]
const PREFERRED_VARIABLE: &str = "TERMINAL";

/// How one terminal emulator takes the command to run: the words that go before it.
struct Emulator {
    program: &'static str,
    before_command: &'static [&'static str],
}

/// The distribution's own default first, then the desktops' terminals, then the common standalone ones.
const KNOWN: &[Emulator] = &[
    Emulator {
        program: "x-terminal-emulator",
        before_command: &["-e"],
    },
    Emulator {
        program: "gnome-terminal",
        before_command: &["--"],
    },
    Emulator {
        program: "ptyxis",
        before_command: &["--"],
    },
    Emulator {
        program: "konsole",
        before_command: &["-e"],
    },
    Emulator {
        program: "xfce4-terminal",
        before_command: &["-x"],
    },
    Emulator {
        program: "kitty",
        before_command: &[],
    },
    Emulator {
        program: "alacritty",
        before_command: &["-e"],
    },
    Emulator {
        program: "wezterm",
        before_command: &["start", "--"],
    },
    Emulator {
        program: "foot",
        before_command: &[],
    },
    Emulator {
        program: "xterm",
        before_command: &["-e"],
    },
];
/// What most emulators outside the list accept.
const USUAL_BEFORE_COMMAND: &[&str] = &["-e"];

// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
struct Chosen {
    program: PathBuf,
    before_command: &'static [&'static str],
}

/// The user's own terminal when it is installed, else the first known one that is.
// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn choose(preferred: Option<&str>, find: impl Fn(&str) -> Option<PathBuf>) -> Option<Chosen> {
    let own = preferred.filter(|name| !name.is_empty()).and_then(|name| {
        let program = find(name)?;
        let file_name = Path::new(name).file_name()?.to_str()?;
        let before_command = KNOWN
            .iter()
            .find(|emulator| emulator.program == file_name)
            .map_or(USUAL_BEFORE_COMMAND, |emulator| emulator.before_command);
        Some(Chosen {
            program,
            before_command,
        })
    });
    own.or_else(|| {
        KNOWN.iter().find_map(|emulator| {
            Some(Chosen {
                program: find(emulator.program)?,
                before_command: emulator.before_command,
            })
        })
    })
}

/// The emulator closes the window when the script ends, so a clean end just ends it. A failure
/// hands the window to the user's shell instead, so the error stays visible.
// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn script(launch: &Launch) -> String {
    format!(
        "{agent}[ \"$status\" -eq 0 ] || [ -e {marker} ] || exec \"${{SHELL:-{FALLBACK_SHELL}}}\"\n",
        agent = posix::run_agent(launch, FALLBACK_SHELL),
        marker = posix::marker(launch),
    )
}

#[cfg(target_os = "linux")]
pub struct LinuxTerminal;

#[cfg(target_os = "linux")]
impl TerminalLauncher for LinuxTerminal {
    fn open(&self, launch: &Launch) -> Result<(), TerminalError> {
        use std::os::unix::fs::PermissionsExt;
        let failed = |error: std::io::Error| TerminalError(error.to_string());
        std::fs::create_dir_all(&launch.cwd).map_err(failed)?;
        let path = launch.run_dir.join(SCRIPT_NAME);
        std::fs::write(&path, script(launch)).map_err(failed)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).map_err(failed)?;

        let search_path = std::env::var("PATH").unwrap_or_default();
        let preferred = std::env::var(PREFERRED_VARIABLE).ok();
        let chosen = choose(preferred.as_deref(), |name| {
            crate::adapters::shell_env::find_tool(name, &search_path)
        })
        .ok_or_else(|| {
            TerminalError(format!(
                "no terminal emulator found; set {PREFERRED_VARIABLE} to yours"
            ))
        })?;
        let mut child = std::process::Command::new(&chosen.program)
            .args(chosen.before_command)
            .arg(&path)
            .current_dir(&launch.cwd)
            .spawn()
            .map_err(failed)?;
        // Some emulators stay for the whole session; one that is never waited for lingers as a zombie.
        std::thread::spawn(move || drop(child.wait()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(cwd: &str, program: &str, args: &[&str]) -> Launch {
        Launch {
            cwd: PathBuf::from(cwd),
            program: program.into(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            run_dir: PathBuf::from("/unused"),
        }
    }

    fn installed(names: &'static [&'static str]) -> impl Fn(&str) -> Option<PathBuf> {
        move |name| {
            names
                .contains(&name)
                .then(|| PathBuf::from("/usr/bin").join(name))
        }
    }

    #[test]
    fn chooses_a_terminal() {
        // (the user's choice, what is installed, the program and the words before the command)
        type Case = (
            Option<&'static str>,
            &'static [&'static str],
            Option<(&'static str, &'static [&'static str])>,
        );
        let cases: [Case; 8] = [
            (None, &[], None),
            (
                None,
                &["xterm", "gnome-terminal"],
                Some(("/usr/bin/gnome-terminal", &["--"])),
            ),
            (
                None,
                &["x-terminal-emulator", "gnome-terminal"],
                Some(("/usr/bin/x-terminal-emulator", &["-e"])),
            ),
            (
                Some("kitty"),
                &["kitty", "gnome-terminal"],
                Some(("/usr/bin/kitty", &[])),
            ),
            (
                Some("wezterm"),
                &["wezterm"],
                Some(("/usr/bin/wezterm", &["start", "--"])),
            ),
            // One the list does not know gets the usual flag.
            (Some("st"), &["st", "xterm"], Some(("/usr/bin/st", &["-e"]))),
            // One that is not installed is passed over.
            (
                Some("kitty"),
                &["konsole"],
                Some(("/usr/bin/konsole", &["-e"])),
            ),
            (Some(""), &["foot"], Some(("/usr/bin/foot", &[]))),
        ];
        for (preferred, names, expected) in cases {
            let expected = expected.map(|(program, before_command)| Chosen {
                program: PathBuf::from(program),
                before_command,
            });
            assert_eq!(
                choose(preferred, installed(names)),
                expected,
                "{preferred:?} with {names:?}"
            );
        }
    }

    /// A full path keeps its flag: the list is matched by the file name.
    #[test]
    fn a_full_path_is_matched_by_its_file_name() {
        let chosen = choose(Some("/opt/bin/xfce4-terminal"), |name| {
            Some(PathBuf::from(name))
        });
        assert_eq!(
            chosen,
            Some(Chosen {
                program: PathBuf::from("/opt/bin/xfce4-terminal"),
                before_command: &["-x"],
            })
        );
    }

    #[test]
    fn writes_the_expected_script() {
        let text = script(&launch(
            "/home/me/.pr-zero/workspace",
            "claude",
            &["--permission-mode", "dontAsk", "Read it."],
        ));
        assert_eq!(
            text,
            "#!/bin/sh\ncd '/home/me/.pr-zero/workspace' || exit 1\ntrap : INT\n\
             (sleep 1 && { while [ ! -e '/unused/CLOSE' ]; do sleep 2 || exit; done; pkill -TERM -P $$; }) >/dev/null 2>&1 &\n\
             watcher=$!\n\
             \"${SHELL:-/bin/sh}\" -lic 'exec \"$@\"' pr-zero 'claude' '--permission-mode' 'dontAsk' 'Read it.'\n\
             status=$?\n\
             pkill -P \"$watcher\" 2>/dev/null; kill \"$watcher\" 2>/dev/null\n\
             [ \"$status\" -eq 0 ] || [ -e '/unused/CLOSE' ] || exec \"${SHELL:-/bin/sh}\"\n"
        );
    }

    /// Stands in for the user's shell: runs the agent as asked, and leaves a note when it is
    /// started with nothing to run, which is how the script keeps a window open.
    #[cfg(unix)]
    fn stand_in_shell(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("shell");
        let text = "#!/bin/sh\n\
                    if [ \"$1\" = -lic ]; then shift; exec /bin/sh -c \"$@\"; fi\n\
                    : > \"$(dirname \"$0\")/kept-open\"\n";
        std::fs::write(&path, text).expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        path
    }

    /// Runs the script the way an emulator would and says whether the window was kept open.
    #[cfg(unix)]
    fn run(dir: &Path, command: &Launch) -> (std::process::Output, bool) {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("run.sh");
        std::fs::write(&path, script(command)).expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        let output = std::process::Command::new(&path)
            .env("SHELL", stand_in_shell(dir))
            .stdin(std::process::Stdio::null())
            .output()
            .expect("script runs");
        (output, dir.join("kept-open").exists())
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_agent_keeps_the_window_open() {
        let dir = tempfile::tempdir().expect("tempdir");
        let command = launch(&dir.path().to_string_lossy(), "sh", &["-c", "exit 3"]);
        let (_, kept_open) = run(dir.path(), &command);
        assert!(kept_open);
    }

    #[cfg(unix)]
    #[test]
    fn a_clean_end_lets_the_window_close() {
        let dir = tempfile::tempdir().expect("tempdir");
        let command = launch(&dir.path().to_string_lossy(), "true", &[]);
        let (output, kept_open) = run(dir.path(), &command);
        assert_eq!(output.status.code(), Some(0));
        assert!(!kept_open);
    }

    /// The agent never leaves on its own; the marker ends it, and that is not a failure.
    #[cfg(unix)]
    #[test]
    fn the_close_marker_ends_a_waiting_agent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut command = launch(&dir.path().to_string_lossy(), "sleep", &["600"]);
        command.run_dir = dir.path().join("run 'one'");
        std::fs::create_dir_all(&command.run_dir).expect("mkdir");
        std::fs::write(
            command
                .run_dir
                .join(pr_zero_core::domain::run_folder::CLOSE_FILE),
            "",
        )
        .expect("marker");
        let (output, kept_open) = run(dir.path(), &command);
        assert_eq!(output.status.code(), Some(0));
        assert!(!kept_open, "ended on request, so the window may close");
    }

    /// Every argument must arrive unchanged, and nothing inside one may run.
    #[cfg(unix)]
    #[test]
    fn awkward_arguments_survive_a_real_shell() {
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
        // The stand-in program prints its arguments one per line.
        let mut command = launch(&cwd.to_string_lossy(), "printf", &args);
        command.args.insert(0, "%s\\n".into());

        let (output, _) = run(dir.path(), &command);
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
