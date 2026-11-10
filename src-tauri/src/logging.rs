//! Log file with daily rotation. Messages never carry tokens, diffs, finding texts or PR descriptions.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

const FILE_PREFIX: &str = "pr-zero";
const FILE_SUFFIX: &str = "log";
const KEPT_FILES: usize = 7;

/// Starts logging into the folder; the returned guard flushes the file when dropped.
pub fn start(dir: &Path) -> Option<WorkerGuard> {
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(FILE_PREFIX)
        .filename_suffix(FILE_SUFFIX)
        .max_log_files(KEPT_FILES)
        .build(dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let subscriber = tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .finish();
    // A second start (there is none) would simply keep the first logger.
    tracing::subscriber::set_global_default(subscriber).ok()?;
    Some(guard)
}
