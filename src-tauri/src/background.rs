//! Work that goes on without a window: finished runs, inbox polling, the badge.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use pr_zero_core::app::housekeeping::{housekeeping, Housekeeping};
use pr_zero_core::app::ingest_review::{ingest_review, IngestOutcome};
use pr_zero_core::app::sync_inbox::sync_inbox;
use pr_zero_core::app::{runs, settings, Deps};
use pr_zero_core::domain::config::Config;
use pr_zero_core::domain::inbox::{menu_entries, waiting, Inbox};
use pr_zero_core::domain::notify_diff::{Notification, NotifyKind};
use pr_zero_core::domain::pr::RunId;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;
use tokio::sync::mpsc;

use crate::adapters::watcher::{self, Signal};
use crate::bootstrap::AppState;
use crate::ipc::error::AppError;
use crate::ipc::events::{InboxUpdated, RunUpdated, RunsChanged};
use crate::tray;
#[cfg(not(target_os = "macos"))]
use crate::window;

/// Run timeouts are counted in hours and retention in days; checking this often is plenty.
const HOUSEKEEPING_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// After a failed poll the wait doubles, up to this.
const MAX_BACKOFF: Duration = Duration::from_secs(15 * 60);

/// Picks up finished runs: once for what happened while the app was closed, then as files appear.
pub async fn watch_runs(app: AppHandle, data_root: PathBuf) {
    let state = app.state::<AppState>();
    let deps = match state.deps().await {
        Ok(deps) => deps,
        Err(error) => {
            tracing::warn!("background work is off: {}", error.message);
            return;
        }
    };
    let (sender, mut receiver) = mpsc::unbounded_channel::<(RunId, Signal)>();

    // File events from before this start are gone, so active runs are checked once directly.
    for run in runs::all(&deps).unwrap_or_default() {
        if run.status.is_active() {
            let _ = sender.send((run.id, Signal::Done));
        }
    }
    let on_signal = move |run, signal| drop(sender.send((run, signal)));
    match watcher::watch_run_folders(&data_root.join("runs"), on_signal) {
        Ok(handle) => state.keep_watcher(handle),
        Err(error) => tracing::warn!("run folders are not watched: {error}"),
    }

    while let Some((run_id, signal)) = receiver.recv().await {
        // Progress only changes what the open screen shows.
        if signal == Signal::Progress {
            if let Err(error) = (RunUpdated { run_id }).emit(&app) {
                tracing::warn!("run update was not delivered: {error}");
            }
            continue;
        }
        match ingest_review(&deps, &run_id) {
            Ok(IngestOutcome::Ignored) => {}
            Ok(outcome) => {
                if outcome == IngestOutcome::Ready {
                    announce_ready(&deps, &run_id);
                }
                if let Err(error) = (RunUpdated { run_id }).emit(&app) {
                    tracing::warn!("run update was not delivered: {error}");
                }
            }
            // A marker in a folder that is not a known run; nothing to do.
            Err(error) => tracing::warn!("finished run was not read: {error}"),
        }
    }
}

fn announce_ready(deps: &Deps, run_id: &RunId) {
    let Ok(run) = runs::get(deps, run_id) else {
        return;
    };
    let notification = Notification {
        id: format!("ready:{}", run_id.as_str()),
        kind: NotifyKind::AgentReviewReady,
        pr: run.pr,
        title: run.title,
    };
    if let Err(error) = deps.notifier.notify(&notification) {
        tracing::warn!("{error}");
    }
}

/// Polls the host for as long as the app runs; errors only slow it down.
pub async fn poll_inbox(app: AppHandle) {
    let mut backoff: Option<Duration> = None;
    loop {
        let wait = match refresh_inbox(&app).await {
            Ok(_) => {
                backoff = None;
                poll_interval(&app).await
            }
            Err(error) => {
                tracing::warn!("inbox poll failed: {:?}", error.kind);
                let next = backoff.map_or(poll_interval(&app).await, |last| {
                    (last * 2).min(MAX_BACKOFF)
                });
                backoff = Some(next);
                next
            }
        };
        tokio::time::sleep(wait).await;
    }
}

async fn poll_interval(app: &AppHandle) -> Duration {
    let state = app.state::<AppState>();
    let Ok(deps) = state.deps().await else {
        return MAX_BACKOFF;
    };
    let configured = settings::load(&deps).map_or(0, |settings| settings.poll_interval_secs);
    Duration::from_secs(configured.max(deps.config.min_poll_interval_secs))
}

/// One poll, with the result pushed to the tray, the Dock and an open window.
pub async fn refresh_inbox(app: &AppHandle) -> Result<Inbox, AppError> {
    let state = app.state::<AppState>();
    let deps: Arc<Deps> = state.deps().await?;
    let outcome = sync_inbox(&deps).await.map_err(AppError::from);
    {
        let mut status = state
            .inbox_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match &outcome {
            Ok(_) => {
                status.synced_at = Some(deps.clock.now());
                status.problem = None;
            }
            Err(error) => status.problem = Some(error.clone()),
        }
    }
    let synced = match outcome {
        Ok(synced) => synced,
        Err(error) => {
            // The lists stay as they were; the window only learns they are getting old.
            if let Err(failed) = InboxUpdated.emit(app) {
                tracing::warn!("inbox update was not delivered: {failed}");
            }
            return Err(error);
        }
    };
    publish_inbox(app, &synced.inbox, &deps.config);
    if synced.runs_changed {
        if let Err(error) = RunsChanged.emit(app) {
            tracing::warn!("run list update was not delivered: {error}");
        }
    }
    Ok(synced.inbox)
}

/// Shows the count everywhere it is visible and tells an open window to redraw.
pub fn publish_inbox(app: &AppHandle, inbox: &Inbox, config: &Config) {
    let state = app.state::<AppState>();
    let pinned = state.last_notified();
    tray::set_entries(app, &menu_entries(inbox, pinned.as_ref(), config));
    state.badge.store(inbox.badge, Ordering::Relaxed);
    tray::set_badge(app, waiting(inbox));
    // macOS has an app-wide badge; elsewhere the badge hangs on a window and waits for one.
    #[cfg(target_os = "macos")]
    crate::dock::set_badge(app, inbox.badge);
    #[cfg(not(target_os = "macos"))]
    window::set_badge(app, inbox.badge);
    if let Err(error) = InboxUpdated.emit(app) {
        tracing::warn!("inbox update was not delivered: {error}");
    }
}

/// Takes a reviewed pull request off the lists without waiting for the next regular poll.
pub async fn refresh_after_post(app: AppHandle) {
    let delays = match app.state::<AppState>().deps().await {
        Ok(deps) => deps.config.refresh_after_post_secs.clone(),
        Err(_) => return,
    };
    let mut elapsed = 0;
    for at in delays {
        tokio::time::sleep(Duration::from_secs(at.saturating_sub(elapsed))).await;
        elapsed = elapsed.max(at);
        if let Err(error) = refresh_inbox(&app).await {
            tracing::warn!("inbox refresh after publishing failed: {:?}", error.kind);
        }
    }
}

/// Times out stuck runs and removes old ones: once at startup, then at a slow pace.
pub async fn keep_house(app: AppHandle) {
    loop {
        let state = app.state::<AppState>();
        if let Ok(deps) = state.deps().await {
            match housekeeping(&deps).await {
                Ok(report) if report != Housekeeping::default() => {
                    if let Err(error) = RunsChanged.emit(&app) {
                        tracing::warn!("run list update was not delivered: {error}");
                    }
                }
                Ok(_) => {}
                Err(error) => tracing::warn!("housekeeping failed: {error}"),
            }
        }
        tokio::time::sleep(HOUSEKEEPING_INTERVAL).await;
    }
}
