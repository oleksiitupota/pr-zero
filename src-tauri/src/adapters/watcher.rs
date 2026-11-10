//! Watches run folders for the agent's completion marker.

use std::path::Path;

use notify::{recommended_watcher, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use pr_zero_core::domain::pr::RunId;
use pr_zero_core::domain::run_folder::DONE_FILE;

/// Calls `on_done` with the run id whenever a marker appears or changes. Dropping the watcher stops it.
pub fn watch_done_files(
    runs_dir: &Path,
    on_done: impl Fn(RunId) + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    std::fs::create_dir_all(runs_dir)?;
    let mut watcher = recommended_watcher(move |event: notify::Result<Event>| {
        let Ok(event) = event else {
            return;
        };
        if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
            return;
        }
        for run in event.paths.iter().filter_map(|path| run_of_marker(path)) {
            on_done(run);
        }
    })?;
    watcher.watch(runs_dir, RecursiveMode::Recursive)?;
    Ok(watcher)
}

/// The marker sits directly in the run folder, and the folder is named after the run.
fn run_of_marker(path: &Path) -> Option<RunId> {
    if path.file_name()? != DONE_FILE {
        return None;
    }
    let run = path.parent()?.file_name()?.to_str()?;
    Some(RunId::new(run))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn recognizes_only_the_marker_file() {
        assert_eq!(
            run_of_marker(Path::new("/d/runs/ab12cd34/DONE")),
            Some(RunId::new("ab12cd34"))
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
        let _watcher = watch_done_files(&runs, move |run| drop(sender.send(run))).expect("watch");

        let run_dir = runs.join("ab12cd34");
        std::fs::create_dir_all(&run_dir).expect("mkdir");
        std::fs::write(run_dir.join("review.json"), "{}").expect("write");
        std::fs::write(run_dir.join("DONE"), "ab12cd34\n").expect("write");

        let reported = receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("marker is reported");
        assert_eq!(reported, RunId::new("ab12cd34"));
    }
}
