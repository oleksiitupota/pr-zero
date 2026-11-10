//! Thin command handlers: call a use case, convert the error.

use pr_zero_core::app::abandon_run::abandon_run as abandon_run_use_case;
use pr_zero_core::app::ingest_review::ingest_review;
use pr_zero_core::app::load_review::{load_review as load_review_use_case, ReviewView};
use pr_zero_core::app::lookup_pr::{lookup_pr as lookup_pr_use_case, PrLookup};
use pr_zero_core::app::post_review::post_review as post_review_use_case;
use pr_zero_core::app::review_options::{review_options as review_options_use_case, ReviewOptions};
use pr_zero_core::app::start_review::{start_review as start_review_use_case, StartReviewInput};
use pr_zero_core::app::sync_inbox::{current_inbox, set_hidden};
use pr_zero_core::app::update_compose::update_compose as update_compose_use_case;
use pr_zero_core::app::{runs, settings};
use pr_zero_core::domain::compose::ComposeChange;
use pr_zero_core::domain::inbox::Inbox;
use pr_zero_core::domain::pr::{PrRef, RunId};
use pr_zero_core::domain::run::Run;
use pr_zero_core::domain::settings::{Settings, SettingsPatch};
use tauri::State;

use super::dto::{AppInfo, StartReviewRequest};
use super::error::AppError;
use crate::background;
use crate::bootstrap::AppState;
use crate::focus::FocusTarget;

#[tauri::command]
#[specta::specta]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn lookup_pr(state: State<'_, AppState>, url: String) -> Result<PrLookup, AppError> {
    let deps = state.deps().await?;
    Ok(lookup_pr_use_case(&deps, &url).await?)
}

/// Fetches the pull request into the local clone and says which roles and mode fit it.
#[tauri::command]
#[specta::specta]
pub async fn review_options(
    state: State<'_, AppState>,
    pr: PrRef,
    clone_path: Option<String>,
) -> Result<ReviewOptions, AppError> {
    let deps = state.deps().await?;
    Ok(review_options_use_case(&deps, &pr, clone_path.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn start_review(
    state: State<'_, AppState>,
    request: StartReviewRequest,
) -> Result<Run, AppError> {
    let deps = state.deps().await?;
    let input = StartReviewInput {
        pr: request.pr,
        mode: request.mode,
        role_ids: request.role_ids,
        clone_path: request.clone_path,
    };
    Ok(start_review_use_case(&deps, input).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_runs(state: State<'_, AppState>) -> Result<Vec<Run>, AppError> {
    let deps = state.deps().await?;
    Ok(runs::all(&deps)?)
}

/// Checks for output first, so the view is right even if a file event was missed.
#[tauri::command]
#[specta::specta]
pub async fn load_review(
    state: State<'_, AppState>,
    run_id: RunId,
) -> Result<ReviewView, AppError> {
    let deps = state.deps().await?;
    ingest_review(&deps, &run_id)?;
    Ok(load_review_use_case(&deps, &run_id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn abandon_run(state: State<'_, AppState>, run_id: RunId) -> Result<Run, AppError> {
    let deps = state.deps().await?;
    Ok(abandon_run_use_case(&deps, &run_id)?)
}

/// One decision or edit on a ready review; returns the refreshed view.
#[tauri::command]
#[specta::specta]
pub async fn update_compose(
    state: State<'_, AppState>,
    run_id: RunId,
    change: ComposeChange,
) -> Result<ReviewView, AppError> {
    let deps = state.deps().await?;
    update_compose_use_case(&deps, &run_id, change)?;
    Ok(load_review_use_case(&deps, &run_id).await?)
}

/// Publishes the accepted findings. Only ever called from the user's explicit click.
#[tauri::command]
#[specta::specta]
pub async fn post_review(
    state: State<'_, AppState>,
    run_id: RunId,
) -> Result<ReviewView, AppError> {
    let deps = state.deps().await?;
    post_review_use_case(&deps, &run_id).await?;
    Ok(load_review_use_case(&deps, &run_id).await?)
}

/// The inbox from the last poll; none until the first poll has finished.
#[tauri::command]
#[specta::specta]
pub async fn get_inbox(state: State<'_, AppState>) -> Result<Option<Inbox>, AppError> {
    let deps = state.deps().await?;
    Ok(current_inbox(&deps)?)
}

/// Polls the host now instead of waiting for the next round.
#[tauri::command]
#[specta::specta]
pub async fn refresh_inbox(app: tauri::AppHandle) -> Result<Inbox, AppError> {
    background::refresh_inbox(&app).await
}

/// Hides a pull request until it changes, or shows it again.
#[tauri::command]
#[specta::specta]
pub async fn set_pr_hidden(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    pr_id: String,
    hidden: bool,
) -> Result<Inbox, AppError> {
    let deps = state.deps().await?;
    let inbox = set_hidden(&deps, &pr_id, hidden)?;
    background::publish_inbox(&app, &inbox);
    Ok(inbox)
}

/// Opens a pull request page in the system browser; nothing but the host's https pages.
#[tauri::command]
#[specta::specta]
pub fn open_in_browser(app: tauri::AppHandle, url: String) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    if !url.starts_with(ALLOWED_URL_PREFIX) {
        return Err(AppError::invalid_input("only GitHub pages can be opened"));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(AppError::internal)
}

const ALLOWED_URL_PREFIX: &str = "https://github.com/";

/// What the last clicked notification was about; handed over once.
#[tauri::command]
#[specta::specta]
pub fn take_focus_target(state: State<'_, AppState>) -> Option<FocusTarget> {
    state.focus.take()
}

#[tauri::command]
#[specta::specta]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, AppError> {
    let deps = state.deps().await?;
    Ok(settings::load(&deps)?)
}

/// Saves a change from the settings screen and polls again, since it may change the inbox.
#[tauri::command]
#[specta::specta]
pub async fn update_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<Settings, AppError> {
    let deps = state.deps().await?;
    let saved = settings::update(&deps, |current| current.apply(patch, &deps.config))?;
    tauri::async_runtime::spawn(async move {
        // The poll loop reports its own failures; this one is only a courtesy refresh.
        let _ = background::refresh_inbox(&app).await;
    });
    Ok(saved)
}
