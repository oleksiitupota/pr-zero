//! Thin command handlers: call a use case, convert the error.

use pr_zero_core::app::abandon_run::abandon_run as abandon_run_use_case;
use pr_zero_core::app::check_drift::check_drift as check_drift_use_case;
use pr_zero_core::app::discover_clones::discover_clones as discover_clones_use_case;
use pr_zero_core::app::ingest_review::ingest_review;
use pr_zero_core::app::list_runs::{list_runs as list_runs_use_case, RunSummary};
use pr_zero_core::app::load_review::{load_review as load_review_use_case, ReviewView};
use pr_zero_core::app::lookup_pr::{lookup_pr as lookup_pr_use_case, PrLookup};
use pr_zero_core::app::open_in_editor::{
    open_clone_in_editor as open_clone_in_editor_use_case,
    open_in_editor as open_in_editor_use_case,
};
use pr_zero_core::app::personal_modes::{self, ModeSettings};
use pr_zero_core::app::personal_roles::{self, RoleDraft, RoleList};
use pr_zero_core::app::post_review::post_review as post_review_use_case;
use pr_zero_core::app::preview_prompt::{preview_prompt as preview_prompt_use_case, PreviewFile};
use pr_zero_core::app::preview_review::preview_review as preview_review_use_case;
use pr_zero_core::app::restart_run::restart_run as restart_run_use_case;
use pr_zero_core::app::review_options::{review_options as review_options_use_case, ReviewOptions};
use pr_zero_core::app::settings;
use pr_zero_core::app::start_review::start_review as start_review_use_case;
use pr_zero_core::app::sync_inbox::{
    change_repo_list as change_repo_list_use_case, current_inbox, set_hidden, set_queued,
    set_repo_shown as set_repo_shown_use_case, RepoListChange,
};
use pr_zero_core::app::trial_launch::{trial_launch, TrialLaunchError};
use pr_zero_core::app::update_compose::update_compose as update_compose_use_case;
use pr_zero_core::domain::compose::{ComposeChange, Drift, OutgoingReview};
use pr_zero_core::domain::inbox::Inbox;
use pr_zero_core::domain::modes::Thresholds;
use pr_zero_core::domain::pr::{PrRef, RunId};
use pr_zero_core::domain::run::{Effort, Run, MODEL_ALIASES};
use pr_zero_core::domain::settings::{
    EditorChoice, ReviewLanguage, Settings, SettingsPatch, REVIEW_LANGUAGES,
};
use tauri::State;

use super::dto::{AppInfo, EnvironmentReport, InboxStatus, StartReviewRequest, ToolStatus};
use super::error::AppError;
use crate::adapters::shell_env;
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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    request: StartReviewRequest,
) -> Result<Run, AppError> {
    let deps = state.deps().await?;
    let started = start_review_use_case(&deps, request.into()).await;
    // The row now has a run and has left the queue, whether the launch worked or not.
    if let Ok(Some(inbox)) = current_inbox(&deps) {
        background::publish_inbox(&app, &inbox, &deps.config);
    }
    Ok(started?)
}

/// What Claude would be given for this review; nothing is written or started.
#[tauri::command]
#[specta::specta]
pub async fn preview_prompt(
    state: State<'_, AppState>,
    request: StartReviewRequest,
) -> Result<Vec<PreviewFile>, AppError> {
    let deps = state.deps().await?;
    Ok(preview_prompt_use_case(&deps, request.into()).await?)
}

/// The thresholds for suggesting a mode, with the shipped ones to compare against.
#[tauri::command]
#[specta::specta]
pub async fn mode_settings(state: State<'_, AppState>) -> Result<ModeSettings, AppError> {
    Ok(personal_modes::mode_settings(&*state.deps().await?)?)
}

#[tauri::command]
#[specta::specta]
pub async fn save_mode_settings(
    state: State<'_, AppState>,
    wanted: Thresholds,
) -> Result<ModeSettings, AppError> {
    Ok(personal_modes::save_mode_settings(
        &*state.deps().await?,
        wanted,
    )?)
}

/// Gives the run up and starts the same review again; returns the new run.
#[tauri::command]
#[specta::specta]
pub async fn restart_run(state: State<'_, AppState>, run_id: RunId) -> Result<Run, AppError> {
    let deps = state.deps().await?;
    Ok(restart_run_use_case(&deps, &run_id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_runs(state: State<'_, AppState>) -> Result<Vec<RunSummary>, AppError> {
    let deps = state.deps().await?;
    Ok(list_runs_use_case(&deps)?)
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

/// Asks the host whether the pull request moved since the run; returns the refreshed view.
#[tauri::command]
#[specta::specta]
pub async fn check_drift(
    state: State<'_, AppState>,
    run_id: RunId,
) -> Result<ReviewView, AppError> {
    let deps = state.deps().await?;
    check_drift_use_case(&deps, &run_id).await?;
    Ok(load_review_use_case(&deps, &run_id).await?)
}

/// Publishes the accepted findings. Only ever called from the user's explicit click.
#[tauri::command]
#[specta::specta]
pub async fn post_review(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    run_id: RunId,
    seen: Drift,
) -> Result<ReviewView, AppError> {
    let deps = state.deps().await?;
    post_review_use_case(&deps, &run_id, seen).await?;
    tauri::async_runtime::spawn(background::refresh_after_post(app));
    Ok(load_review_use_case(&deps, &run_id).await?)
}

/// The exact review a click on "post" would publish; nothing is sent.
#[tauri::command]
#[specta::specta]
pub async fn preview_review(
    state: State<'_, AppState>,
    run_id: RunId,
    seen: Drift,
) -> Result<OutgoingReview, AppError> {
    let deps = state.deps().await?;
    Ok(preview_review_use_case(&deps, &run_id, seen).await?)
}

/// The inbox from the last poll; none until the first poll has finished.
#[tauri::command]
#[specta::specta]
pub async fn get_inbox(state: State<'_, AppState>) -> Result<Option<Inbox>, AppError> {
    let deps = state.deps().await?;
    Ok(current_inbox(&deps)?)
}

/// When the host last answered, and what went wrong since.
#[tauri::command]
#[specta::specta]
pub fn inbox_status(state: State<'_, AppState>) -> InboxStatus {
    state
        .inbox_status
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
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
    background::publish_inbox(&app, &inbox, &deps.config);
    Ok(inbox)
}

/// Puts a pull request into my review queue or takes it out; it only remembers the order.
#[tauri::command]
#[specta::specta]
pub async fn set_pr_queued(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    pr_id: String,
    queued: bool,
) -> Result<Inbox, AppError> {
    let deps = state.deps().await?;
    let inbox = set_queued(&deps, &pr_id, queued)?;
    background::publish_inbox(&app, &inbox, &deps.config);
    Ok(inbox)
}

/// Shows a repository in the inbox, or puts it aside; the count everywhere follows.
#[tauri::command]
#[specta::specta]
pub async fn set_repo_shown(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    repo: String,
    shown: bool,
) -> Result<Inbox, AppError> {
    let deps = state.deps().await?;
    let inbox = set_repo_shown_use_case(&deps, &repo, shown)?;
    background::publish_inbox(&app, &inbox, &deps.config);
    Ok(inbox)
}

/// Adds or removes a repository on the list of what is polled, then polls with the new list.
#[tauri::command]
#[specta::specta]
pub async fn change_repo_list(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    change: RepoListChange,
) -> Result<Inbox, AppError> {
    let deps = state.deps().await?;
    change_repo_list_use_case(&deps, change)?;
    background::refresh_inbox(&app).await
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

/// Opens the code a run reviewed in the user's editor; only ever called from an explicit click.
#[tauri::command]
#[specta::specta]
pub async fn open_in_editor(state: State<'_, AppState>, run_id: RunId) -> Result<(), AppError> {
    let deps = state.deps().await?;
    Ok(open_in_editor_use_case(&deps, &run_id).await?)
}

/// Opens the user's own clone of the repository in the editor; only ever called from an explicit click.
#[tauri::command]
#[specta::specta]
pub async fn open_clone_in_editor(state: State<'_, AppState>, pr: PrRef) -> Result<(), AppError> {
    let deps = state.deps().await?;
    Ok(open_clone_in_editor_use_case(&deps, &pr).await?)
}

/// The well-known editors found on this machine, for the picker in the settings.
#[tauri::command]
#[specta::specta]
pub async fn installed_editors(state: State<'_, AppState>) -> Result<Vec<EditorChoice>, AppError> {
    Ok(state.deps().await?.editor.installed().await)
}

/// Model aliases the pickers offer; any full model name can be typed instead.
#[tauri::command]
#[specta::specta]
pub fn model_aliases() -> Vec<String> {
    MODEL_ALIASES.map(str::to_owned).to_vec()
}

/// The roles every review can use: the shipped ones and the user's own.
#[tauri::command]
#[specta::specta]
pub async fn list_roles(state: State<'_, AppState>) -> Result<RoleList, AppError> {
    Ok(personal_roles::list_roles(&*state.deps().await?)?)
}

/// A starting text for a new role; nothing is stored until it is saved.
#[tauri::command]
#[specta::specta]
pub async fn new_role(state: State<'_, AppState>) -> Result<RoleDraft, AppError> {
    Ok(personal_roles::new_role(&*state.deps().await?)?)
}

/// The text of a role for the editor: the user's file, or the shipped role to start from.
#[tauri::command]
#[specta::specta]
pub async fn read_role(state: State<'_, AppState>, id: String) -> Result<RoleDraft, AppError> {
    Ok(personal_roles::read_role(&*state.deps().await?, &id)?)
}

#[tauri::command]
#[specta::specta]
pub async fn save_role(
    state: State<'_, AppState>,
    id: String,
    text: String,
) -> Result<RoleList, AppError> {
    Ok(personal_roles::save_role(
        &*state.deps().await?,
        &id,
        &text,
    )?)
}

/// Removes the user's own file of a role; a shipped role with that id is used again.
#[tauri::command]
#[specta::specta]
pub async fn delete_role(state: State<'_, AppState>, id: String) -> Result<RoleList, AppError> {
    Ok(personal_roles::delete_role(&*state.deps().await?, &id)?)
}

/// Opens the folder of the user's own role files; the path is the app's, never the window's.
#[tauri::command]
#[specta::specta]
pub async fn open_roles_folder(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let folder = state.deps().await?.roles.personal_roles_dir();
    let folder = folder.map_err(AppError::internal)?;
    app.opener()
        .open_path(folder.to_string_lossy(), None::<&str>)
        .map_err(AppError::internal)
}

/// The languages offered for findings; any other name can be typed instead.
#[tauri::command]
#[specta::specta]
pub fn review_languages() -> Vec<ReviewLanguage> {
    REVIEW_LANGUAGES.to_vec()
}

/// Effort levels the pickers offer, the agent's own default first.
#[tauri::command]
#[specta::specta]
pub fn effort_levels() -> Vec<Effort> {
    Effort::ALL.to_vec()
}

/// Lets the user point at a folder in the system file browser; `None` when they cancel.
#[tauri::command]
#[specta::specta]
pub async fn pick_folder(app: tauri::AppHandle) -> Result<Option<String>, AppError> {
    use tauri_plugin_dialog::DialogExt;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |folder| {
        // The receiver only goes away if the command was dropped; nobody is left to tell.
        let _ = sender.send(folder);
    });
    let folder = receiver.await.map_err(AppError::internal)?;
    folder
        .map(|path| path.into_path().map_err(AppError::internal))
        .transpose()
        .map(|path| path.map(|path| path.to_string_lossy().into_owned()))
}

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
    let saved = settings::apply_patch(&deps, patch)?;
    tauri::async_runtime::spawn(async move {
        // The poll loop reports its own failures; this one is only a courtesy refresh.
        let _ = background::refresh_inbox(&app).await;
    });
    Ok(saved)
}

/// Looks for local clones below a folder (the remembered one when none is given).
#[tauri::command]
#[specta::specta]
pub async fn discover_clones(
    state: State<'_, AppState>,
    root: Option<String>,
) -> Result<Settings, AppError> {
    let deps = state.deps().await?;
    Ok(discover_clones_use_case(&deps, root.as_deref()).await?)
}

/// Looks for the tools and the signed-in account; shown at first start and from the settings.
#[tauri::command]
#[specta::specta]
pub async fn check_environment(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<EnvironmentReport, AppError> {
    use tauri_plugin_autostart::ManagerExt;
    let deps = state.deps().await?;
    let path_env = shell_env::login_shell_path()
        .await
        .or_else(|| std::env::var("PATH").ok());
    let chosen = settings::load(&deps)?;
    let agent_bin = chosen
        .agents
        .first()
        .map_or_else(|| "claude".to_owned(), |agent| agent.bin.clone());
    let (git, gh, claude) = (
        tool_status(
            chosen.git_path.as_deref().unwrap_or("git"),
            path_env.as_deref(),
        )
        .await,
        tool_status(
            chosen.gh_path.as_deref().unwrap_or("gh"),
            path_env.as_deref(),
        )
        .await,
        tool_status(&agent_bin, path_env.as_deref()).await,
    );
    let (account, account_problem) = match deps.git_host.viewer().await {
        Ok(login) => (Some(login), None),
        Err(error) => (None, Some(AppError::from(error).kind)),
    };
    Ok(EnvironmentReport {
        ready: git.found && gh.found && claude.found && account.is_some(),
        git,
        gh,
        claude,
        account,
        account_problem,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
    })
}

/// A name is looked up on the login shell's PATH; a path is used as it is.
async fn tool_status(name: &str, path_env: Option<&str>) -> ToolStatus {
    let path = if name.contains(std::path::MAIN_SEPARATOR) {
        Some(std::path::PathBuf::from(name)).filter(|path| path.is_file())
    } else {
        path_env.and_then(|path_env| shell_env::find_tool(name, path_env))
    };
    let version = match &path {
        Some(path) => shell_env::tool_version(path, path_env).await,
        None => None,
    };
    ToolStatus {
        found: path.is_some(),
        path: path.map(|path| path.to_string_lossy().into_owned()),
        version,
    }
}

/// Opens the agent once in the session folder, to check the launch and accept the folder trust question.
#[tauri::command]
#[specta::specta]
pub async fn test_terminal(state: State<'_, AppState>) -> Result<(), AppError> {
    let deps = state.deps().await?;
    trial_launch(&deps).map_err(|error| match error {
        TrialLaunchError::State(state) => state.into(),
        other => AppError::internal(other),
    })
}

/// Starts the app at login (in the tray, without a window), or stops doing so.
#[tauri::command]
#[specta::specta]
pub fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<bool, AppError> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    let changed = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    changed.map_err(AppError::internal)?;
    manager.is_enabled().map_err(AppError::internal)
}
