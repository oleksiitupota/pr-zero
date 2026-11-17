//! Watches run folders for the agent's completion marker and its progress file.

use std::path::Path;

use notify::{recommended_watcher, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use pr_zero_core::domain::pr::RunId;
use pr_zero_core::domain::run_folder::{DONE_FILE, PROGRESS_FILE};

/// What the agent wrote in a run folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Done,
    Progress,
}

/// Calls `on_signal` whenever a marker or the progress file appears or changes. Dropping the watcher stops it.
pub fn watch_run_folders(
    runs_dir: &Path,
    on_signal: impl Fn(RunId, Signal) + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    std::fs::create_dir_all(runs_dir)?;
    let mut watcher = recommended_watcher(move |event: notify::Result<Event>| {
        let Ok(event) = event else {
            return;
        };
        if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
            return;
        }
        for (run, signal) in event.paths.iter().filter_map(|path| run_of_marker(path)) {
            on_signal(run, signal);
        }
    })?;
    watcher.watch(runs_dir, RecursiveMode::Recursive)?;
    Ok(watcher)
}

/// The files sit directly in the run folder, and the folder is named after the run.
fn run_of_marker(path: &Path) -> Option<(RunId, Signal)> {
    let name = path.file_name()?;
    let signal = if name == DONE_FILE {
        Signal::Done
    } else if name == PROGRESS_FILE {
        Signal::Progress
    } else {
        return None;
    };
    let run = path.parent()?.file_name()?.to_str()?;
    Some((RunId::new(run), signal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn recognizes_only_the_marker_and_the_progress_file() {
        assert_eq!(
            run_of_marker(Path::new("/d/runs/ab12cd34/DONE")),
            Some((RunId::new("ab12cd34"), Signal::Done))
        );
        assert_eq!(
            run_of_marker(Path::new("/d/runs/ab12cd34/progress.json")),
            Some((RunId::new("ab12cd34"), Signal::Progress))
        );
        assert_eq!(
            run_of_marker(Path::new("/d/runs/ab12cd34/review.json")),
            None
        );
        assert_eq!(run_of_marker(Path::new("/d/runs/ab12cd34/DONE.txt")), None);
    }

    #[test]
    fn reports_a_marker_written_after_start() {
        let dir = tempfile::tempdir().expect("tempdir");
        let runs = dir.path().canonicalize().expect("canonical").join("runs");
        let (sender, receiver) = mpsc::channel();
        let _watcher =
            watch_run_folders(&runs, move |run, signal| drop(sender.send((run, signal))))
                .expect("watch");

        let run_dir = runs.join("ab12cd34");
        std::fs::create_dir_all(&run_dir).expect("mkdir");
        std::fs::write(run_dir.join("review.json"), "{}").expect("write");

        // Written again until seen: a folder made a moment ago may not be watched yet on Linux,
        // while a real agent writes minutes after its folder appears.
        let mut seen = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !(seen.contains(&Signal::Done) && seen.contains(&Signal::Progress)) {
            assert!(std::time::Instant::now() < deadline, "signals are reported");
            std::fs::write(run_dir.join("progress.json"), "{}").expect("write");
            std::fs::write(run_dir.join("DONE"), "ab12cd34\n").expect("write");
            while let Ok((run, signal)) = receiver.recv_timeout(Duration::from_millis(200)) {
                assert_eq!(run, RunId::new("ab12cd34"));
                seen.push(signal);
            }
        }
    }
}
