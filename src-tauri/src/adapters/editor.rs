//! Finds and starts the user's code editor. The command gets the folder as its only argument.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use async_trait::async_trait;
use pr_zero_core::domain::settings::EditorChoice;
use pr_zero_core::ports::editor::{EditorError, EditorLauncher};
use tokio::process::Command;

use super::shell_env;

/// A well-known editor: its command, and where macOS keeps that command inside the app.
struct KnownEditor {
    name: &'static str,
    bin: &'static str,
    mac_cli: &'static str,
}

const fn known(name: &'static str, bin: &'static str, mac_cli: &'static str) -> KnownEditor {
    KnownEditor { name, bin, mac_cli }
}

/// In the order they are offered; the first one found is used when nothing is chosen.
const KNOWN_EDITORS: [KnownEditor; 8] = [
    known(
        "VS Code",
        "code",
        "Visual Studio Code.app/Contents/Resources/app/bin/code",
    ),
    known(
        "Cursor",
        "cursor",
        "Cursor.app/Contents/Resources/app/bin/cursor",
    ),
    known(
        "Windsurf",
        "windsurf",
        "Windsurf.app/Contents/Resources/app/bin/windsurf",
    ),
    known("Zed", "zed", "Zed.app/Contents/MacOS/cli"),
    known(
        "IntelliJ IDEA",
        "idea",
        "IntelliJ IDEA.app/Contents/MacOS/idea",
    ),
    known(
        "WebStorm",
        "webstorm",
        "WebStorm.app/Contents/MacOS/webstorm",
    ),
    known(
        "RustRover",
        "rustrover",
        "RustRover.app/Contents/MacOS/rustrover",
    ),
    known(
        "Sublime Text",
        "subl",
        "Sublime Text.app/Contents/SharedSupport/bin/subl",
    ),
];
const MAC_APPS_DIR: &str = "/Applications";
/// Keeps a console window from flashing when the editor's command is a script.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct SystemEditors;

#[async_trait]
impl EditorLauncher for SystemEditors {
    async fn installed(&self) -> Vec<EditorChoice> {
        let path_env = search_path().await;
        found_editors(path_env.as_deref(), mac_apps_dir())
    }

    async fn open(&self, command: &str, folder: &Path) -> Result<(), EditorError> {
        if !folder.is_dir() {
            return Err(EditorError::FolderMissing);
        }
        let program = if command.contains(std::path::MAIN_SEPARATOR) {
            PathBuf::from(command)
        } else {
            let path_env = search_path().await;
            locate(command, path_env.as_deref(), mac_apps_dir()).ok_or(EditorError::NotFound)?
        };
        start(&program, folder)
    }
}

/// A GUI-launched app does not see the login shell's search path, so it is asked for.
async fn search_path() -> Option<String> {
    shell_env::login_shell_path()
        .await
        .or_else(|| std::env::var("PATH").ok())
}

fn mac_apps_dir() -> Option<&'static Path> {
    cfg!(target_os = "macos").then(|| Path::new(MAC_APPS_DIR))
}

fn found_editors(path_env: Option<&str>, apps_dir: Option<&Path>) -> Vec<EditorChoice> {
    KNOWN_EDITORS
        .iter()
        .filter_map(|editor| {
            let command = locate(editor.bin, path_env, apps_dir)?;
            Some(EditorChoice {
                name: editor.name.to_owned(),
                command: command.to_string_lossy().into_owned(),
            })
        })
        .collect()
}

/// A command on the search path; for a well-known editor also the one inside its installed app.
fn locate(bin: &str, path_env: Option<&str>, apps_dir: Option<&Path>) -> Option<PathBuf> {
    path_env
        .and_then(|path_env| shell_env::find_tool(bin, path_env))
        .or_else(|| {
            let editor = KNOWN_EDITORS.iter().find(|editor| editor.bin == bin)?;
            Some(apps_dir?.join(editor.mac_cli)).filter(|cli| cli.is_file())
        })
}

/// Starts the editor and lets it go: nothing is written to it or read from it.
fn start(program: &Path, folder: &Path) -> Result<(), EditorError> {
    let mut command = Command::new(program);
    command
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    match command.spawn() {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(EditorError::NotFound),
        Err(error) => Err(EditorError::Failed(error.to_string())),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    fn executable(path: &Path, script: &str) {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, script).expect("write");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }

    /// An editor that only records the argument it was started with.
    fn recording_editor(dir: &Path) -> (PathBuf, PathBuf) {
        let (editor, record) = (dir.join("my editor"), dir.join("record"));
        let script = format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", record.display());
        executable(&editor, &script);
        (editor, record)
    }

    async fn recorded(record: &Path) -> String {
        for _ in 0..100 {
            match std::fs::read_to_string(record) {
                Ok(text) if !text.is_empty() => return text,
                _ => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
        String::new()
    }

    #[tokio::test]
    async fn the_folder_reaches_the_editor_verbatim() {
        let names = [
            "plain",
            "with space",
            "quo'te\"d",
            "dollar$HOME",
            "semi;colon",
            "юнікод",
        ];
        for name in names {
            let dir = tempfile::tempdir().expect("tempdir");
            let (editor, record) = recording_editor(dir.path());
            let folder = dir.path().join(name);
            std::fs::create_dir(&folder).expect("mkdir");
            let command = editor.to_string_lossy();
            SystemEditors
                .open(&command, &folder)
                .await
                .expect("started");
            assert_eq!(recorded(&record).await, folder.to_string_lossy(), "{name}");
        }
    }

    #[tokio::test]
    async fn a_missing_folder_or_editor_is_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (editor, _) = recording_editor(dir.path());
        let gone = dir.path().join("gone");
        assert_eq!(
            SystemEditors.open(&editor.to_string_lossy(), &gone).await,
            Err(EditorError::FolderMissing)
        );
        let missing = dir.path().join("no-editor");
        assert_eq!(
            SystemEditors
                .open(&missing.to_string_lossy(), dir.path())
                .await,
            Err(EditorError::NotFound)
        );
    }

    #[test]
    fn finds_editors_on_the_search_path_and_inside_installed_apps() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (bin, apps) = (dir.path().join("bin"), dir.path().join("Applications"));
        executable(&bin.join("zed"), "#!/bin/sh\n");
        let cursor = apps.join("Cursor.app/Contents/Resources/app/bin/cursor");
        executable(&cursor, "#!/bin/sh\n");
        let path_env = bin.to_string_lossy().into_owned();

        let found = found_editors(Some(&path_env), Some(&apps));
        let listed: Vec<(&str, &str)> = found
            .iter()
            .map(|editor| (editor.name.as_str(), editor.command.as_str()))
            .collect();
        let (cursor, zed) = (cursor.to_string_lossy(), bin.join("zed"));
        assert_eq!(
            listed,
            vec![("Cursor", &*cursor), ("Zed", &*zed.to_string_lossy())]
        );
        assert_eq!(
            found_editors(Some(&path_env), None).len(),
            1,
            "apps are looked into on macOS only"
        );
        assert_eq!(locate("my-own-editor", Some(&path_env), Some(&apps)), None);
    }
}
