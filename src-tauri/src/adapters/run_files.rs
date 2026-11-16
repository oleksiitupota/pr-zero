//! Run folders on disk.

use std::fs;
use std::path::{Component, Path, PathBuf};

use pr_zero_core::domain::pr::RunId;
use pr_zero_core::domain::run::DataLayout;
use pr_zero_core::domain::run_folder::{
    RunFile, CLOSE_FILE, DONE_FILE, PREVIOUS_FILE, PROGRESS_FILE, REVIEW_FILE,
};
use pr_zero_core::ports::run_files::{AgentOutput, RunFiles, RunFilesError};

/// Output larger than this is not a review; reading it would only waste memory.
const MAX_OUTPUT_BYTES: u64 = 8 * 1024 * 1024;

pub struct FsRunFiles {
    layout: DataLayout,
}

impl FsRunFiles {
    pub fn new(layout: DataLayout) -> Self {
        Self { layout }
    }
}

impl RunFiles for FsRunFiles {
    fn write(&self, run: &RunId, files: &[RunFile]) -> Result<(), RunFilesError> {
        fs::create_dir_all(self.layout.workspace()).map_err(io_error)?;
        let run_dir = self.layout.run_dir(run);
        fs::create_dir_all(&run_dir).map_err(io_error)?;
        for file in files {
            let target = run_dir.join(relative(&file.path)?);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(io_error)?;
            }
            fs::write(target, &file.content).map_err(io_error)?;
        }
        Ok(())
    }

    fn read_output(&self, run: &RunId) -> Result<AgentOutput, RunFilesError> {
        let run_dir = self.layout.run_dir(run);
        Ok(AgentOutput {
            review: read_if_present(&run_dir.join(REVIEW_FILE))?,
            done: read_if_present(&run_dir.join(DONE_FILE))?,
            previous: read_if_present(&run_dir.join(PREVIOUS_FILE))?,
            progress: read_if_present(&run_dir.join(PROGRESS_FILE))?,
        })
    }

    fn ask_to_close(&self, run: &RunId) -> Result<(), RunFilesError> {
        let run_dir = self.layout.run_dir(run);
        // A run given up before launch has no folder, and no session to end.
        if !run_dir.is_dir() {
            return Ok(());
        }
        fs::write(run_dir.join(CLOSE_FILE), "").map_err(io_error)
    }

    fn remove(&self, run: &RunId) -> Result<(), RunFilesError> {
        match fs::remove_dir_all(self.layout.run_dir(run)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(io_error(error)),
            _ => Ok(()),
        }
    }
}

/// Only plain relative paths may be written; nothing can escape the run folder.
fn relative(path: &str) -> Result<PathBuf, RunFilesError> {
    let candidate = Path::new(path);
    let plain = !path.is_empty()
        && candidate
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    if !plain {
        return Err(RunFilesError(format!("unsafe file path `{path}`")));
    }
    Ok(candidate.to_path_buf())
}

fn read_if_present(path: &Path) -> Result<Option<String>, RunFilesError> {
    let size = match fs::metadata(path) {
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(error)),
    };
    if size > MAX_OUTPUT_BYTES {
        return Err(RunFilesError(format!("{} is too large", path.display())));
    }
    let bytes = fs::read(path).map_err(io_error)?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

fn io_error(error: std::io::Error) -> RunFilesError {
    RunFilesError(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, content: &str) -> RunFile {
        RunFile {
            path: path.into(),
            content: content.into(),
        }
    }

    #[test]
    fn leaves_the_close_marker_only_in_an_existing_run_folder() {
        let root = tempfile::tempdir().expect("tempdir");
        let layout = DataLayout::new(root.path());
        let run_files = FsRunFiles::new(layout.clone());
        let run = RunId::new("ab12cd34");

        run_files.ask_to_close(&run).expect("nothing to close");
        assert!(!layout.run_dir(&run).exists(), "no folder is made for it");

        run_files
            .write(&run, &[file("prompt.md", "hello")])
            .expect("write");
        run_files.ask_to_close(&run).expect("marker");
        assert!(layout.run_dir(&run).join(CLOSE_FILE).is_file());
    }

    #[test]
    fn writes_the_run_folder_and_reads_the_agent_output() {
        let root = tempfile::tempdir().expect("tempdir");
        let layout = DataLayout::new(root.path());
        let run_files = FsRunFiles::new(layout.clone());
        let run = RunId::new("ab12cd34");

        run_files
            .write(
                &run,
                &[file("prompt.md", "hello"), file("diff/001.patch", "patch")],
            )
            .expect("write");
        let run_dir = layout.run_dir(&run);
        assert_eq!(
            fs::read_to_string(run_dir.join("diff/001.patch")).expect("patch"),
            "patch"
        );
        assert!(layout.workspace().is_dir());
        assert_eq!(
            fs::read_dir(layout.workspace()).expect("workspace").count(),
            0
        );

        let empty = run_files.read_output(&run).expect("read");
        assert_eq!(
            (empty.review, empty.done, empty.previous),
            (None, None, None)
        );

        fs::write(run_dir.join("review.json"), "{}").expect("agent writes");
        fs::write(run_dir.join("DONE"), "ab12cd34\n").expect("agent writes");
        let output = run_files.read_output(&run).expect("read");
        assert_eq!(output.review.as_deref(), Some("{}"));
        assert_eq!(output.done.as_deref(), Some("ab12cd34\n"));

        run_files.remove(&run).expect("remove");
        assert!(!run_dir.exists());
        run_files.remove(&run).expect("removing twice is fine");
    }

    #[test]
    fn refuses_paths_that_leave_the_run_folder() {
        let root = tempfile::tempdir().expect("tempdir");
        let run_files = FsRunFiles::new(DataLayout::new(root.path()));
        let run = RunId::new("ab12cd34");
        for path in ["../escape.txt", "/etc/evil", "a/../../b", ""] {
            assert!(run_files.write(&run, &[file(path, "x")]).is_err(), "{path}");
        }
        assert!(!root.path().join("escape.txt").exists());
    }
}
