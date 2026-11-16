//! Keeps runs from piling up: stuck ones time out, finished ones are removed after a while.

use std::path::Path;

use super::runs::{self, StateError};
use super::{settings, Deps};
use crate::domain::run::Run;
use crate::domain::run_state::{RunEvent, RunStatus};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Housekeeping {
    /// Running too long: the app cannot see a closed terminal, so time decides.
    pub timed_out: u32,
    /// Ready or invalid, but left untouched for the whole retention period.
    pub expired: u32,
    /// Finished long ago: record, run folder and checkout are gone.
    pub removed: u32,
}

pub async fn housekeeping(deps: &Deps) -> Result<Housekeeping, StateError> {
    let now = deps.clock.now().0;
    let timeout = i64::from(deps.config.run_timeout_mins) * MINUTE_MS;
    let retention = i64::from(deps.config.retention_days) * DAY_MS;
    let clones = settings::load(deps)?.clones;
    let mut report = Housekeeping::default();

    for run in runs::all(deps)? {
        let age = now - run.started_at.0;
        match run.status {
            RunStatus::Running if age > timeout => {
                runs::apply_event(deps, &run.id, RunEvent::TimedOut, |_| {})?;
                // Given up on: the session may still sit in a terminal nobody looks at.
                let _ = deps.run_files.ask_to_close(&run.id);
                report.timed_out += 1;
            }
            RunStatus::Ready | RunStatus::Invalid if age > retention => {
                runs::apply_event(deps, &run.id, RunEvent::Expired, |_| {})?;
                report.expired += 1;
            }
            RunStatus::Posted | RunStatus::Abandoned if age > retention => {
                let clone = clones.get(&run.pr.slug()).map(Path::new);
                if remove(deps, &run, clone).await? {
                    report.removed += 1;
                }
            }
            // An active run is never cleaned up, whatever its age.
            _ => {}
        }
    }
    Ok(report)
}

/// Files first: a record without files is harmless, files without a record would stay forever.
/// False when something could not be removed yet; the next round tries again.
async fn remove(deps: &Deps, run: &Run, clone: Option<&Path>) -> Result<bool, StateError> {
    if let Some(clone) = clone {
        // A checkout may still be open in a terminal.
        let worktree = deps.layout.worktree(&run.id);
        if deps.vcs.remove_worktree(clone, &worktree).await.is_err() {
            return Ok(false);
        }
    }
    if deps.run_files.remove(&run.id).is_err() {
        return Ok(false);
    }
    runs::update(deps, |stored| {
        stored.remove(run.id.as_str());
        Ok::<(), StateError>(())
    })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::abandon_run::abandon_run;
    use crate::app::ingest_review::ingest_review;
    use crate::app::start_review::{start_review, StartReviewInput};
    use crate::domain::pr::RunId;
    use crate::domain::review::Mode;
    use crate::fakes::{harness_at, sample_pr, Harness, REVIEW};
    use pollster::block_on;
    use std::sync::atomic::Ordering;

    const HOUR_MS: i64 = 60 * MINUTE_MS;

    fn start(h: &Harness, number: u32) -> RunId {
        let mut pr = sample_pr();
        pr.number = number;
        let input = StartReviewInput {
            pr,
            mode: Mode::Standard,
            role_ids: vec!["general".into()],
            clone_path: Some("/code/web".into()),
            model: None,
            effort: Default::default(),
            preset: None,
        };
        block_on(start_review(&h.deps, input)).expect("started").id
    }

    fn status(h: &Harness, run: &RunId) -> Option<RunStatus> {
        runs::get(&h.deps, run).ok().map(|run| run.status)
    }

    fn later(h: &Harness, millis: i64) -> Housekeeping {
        h.now.fetch_add(millis, Ordering::SeqCst);
        block_on(housekeeping(&h.deps)).expect("housekeeping")
    }

    #[test]
    fn a_stuck_run_times_out_and_untouched_results_expire() {
        let h = harness_at(1_800_000_000_000);
        let stuck = start(&h, 1);
        let ready = start(&h, 2);
        h.run_files.agent_writes(
            &ready,
            Some(&REVIEW.replace("ab12cd34", ready.as_str())),
            true,
        );
        ingest_review(&h.deps, &ready).expect("ingested");

        assert_eq!(
            later(&h, HOUR_MS),
            Housekeeping::default(),
            "nothing is old enough"
        );
        let report = later(&h, 2 * HOUR_MS);
        assert_eq!(
            (report.timed_out, report.expired, report.removed),
            (1, 0, 0)
        );
        assert_eq!(status(&h, &stuck), Some(RunStatus::Abandoned));
        let closed = h.run_files.closed.lock().expect("lock").clone();
        assert!(
            closed.contains(&stuck.as_str().to_owned()),
            "its session is ended"
        );
        assert_eq!(
            status(&h, &ready),
            Some(RunStatus::Ready),
            "a ready review waits for its human"
        );

        let report = later(&h, 7 * DAY_MS);
        assert_eq!((report.expired, report.removed), (1, 1));
        assert_eq!(status(&h, &ready), Some(RunStatus::Abandoned));
        assert_eq!(status(&h, &stuck), None, "the old abandoned run is gone");
    }

    #[test]
    fn finished_runs_are_removed_with_their_files() {
        let h = harness_at(1_800_000_000_000);
        let run = start(&h, 1);
        abandon_run(&h.deps, &run).expect("abandoned");
        assert_eq!(later(&h, 6 * DAY_MS).removed, 0);
        assert_eq!(later(&h, 2 * DAY_MS).removed, 1);

        assert_eq!(status(&h, &run), None);
        assert!(!h
            .run_files
            .written
            .lock()
            .expect("lock")
            .contains_key(run.as_str()));
        let calls = h.vcs.calls.lock().expect("lock");
        assert!(
            calls.contains(&format!(
                "remove-worktree /data/.pr-zero/wt/{}",
                run.as_str()
            )),
            "{calls:?}"
        );
    }

    #[test]
    fn a_checkout_that_cannot_be_removed_is_retried_later() {
        let h = harness_at(1_800_000_000_000);
        let run = start(&h, 1);
        abandon_run(&h.deps, &run).expect("abandoned");
        h.vcs.fail_at.set("remove-worktree");
        assert_eq!(later(&h, 8 * DAY_MS).removed, 0);
        assert_eq!(
            status(&h, &run),
            Some(RunStatus::Abandoned),
            "the record stays until the files are gone"
        );

        h.vcs.fail_at.clear();
        assert_eq!(later(&h, HOUR_MS).removed, 1);
        assert_eq!(status(&h, &run), None);
    }
}
