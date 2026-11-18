//! Composition root: the only place where the app is assembled.

use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use notify::RecommendedWatcher;
use pr_zero_core::app::Deps;
use pr_zero_core::domain::config::Config;
use pr_zero_core::domain::run::DataLayout;
use pr_zero_core::ports::notifier::Notifier;
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::OnceCell;

use crate::adapters::clock::SystemClock;
use crate::adapters::editor::SystemEditors;
use crate::adapters::git_cli::GitCli;
use crate::adapters::github::GitHubHost;
use crate::adapters::jira_cli::JiraCli;
use crate::adapters::json_store::JsonStore;
use crate::adapters::notifier::SystemNotifier;
use crate::adapters::role_catalog::FileCatalog;
use crate::adapters::run_files::FsRunFiles;
use crate::adapters::run_ids::RandomRunIds;
use crate::adapters::shell_env;
use crate::adapters::terminal::PlatformTerminal;
use crate::focus::PendingFocus;
use crate::ipc::error::AppError;
use crate::{background, ipc, tray, window};

/// Passed by autostart so a login launch stays in the tray.
const BACKGROUND_FLAG: &str = "--background";
const DATA_DIR_NAME: &str = ".pr-zero";

#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("tauri: {0}")]
    Tauri(#[from] tauri::Error),
    #[cfg(debug_assertions)]
    #[error(transparent)]
    Bindings(#[from] ipc::BindingsError),
}

/// Shared by all commands. Dependencies are built on first use: finding the tools takes a moment.
pub struct AppState {
    app: AppHandle,
    data_root: PathBuf,
    config_dir: PathBuf,
    deps: OnceCell<Arc<Deps>>,
    /// Kept alive for as long as the app runs.
    watcher: Mutex<Option<RecommendedWatcher>>,
    /// The last inbox count, for a window that opens later.
    pub badge: AtomicU32,
    /// What a clicked notification asks the window to show.
    pub focus: PendingFocus,
    /// Where the latest notification without a target of its own should lead.
    pub last_notified: Mutex<Option<crate::focus::FocusTarget>>,
    /// The outcome of the latest poll, for a window that opens later.
    pub inbox_status: Mutex<crate::ipc::dto::InboxStatus>,
    /// Keeps the log file open; dropping it flushes what is buffered.
    _log: Option<tracing_appender::non_blocking::WorkerGuard>,
}

impl AppState {
    pub async fn deps(&self) -> Result<Arc<Deps>, AppError> {
        self.deps
            .get_or_try_init(|| {
                build_deps(
                    self.app.clone(),
                    self.data_root.clone(),
                    self.config_dir.clone(),
                )
            })
            .await
            .cloned()
    }

    /// The pull request of the latest such notification; it leads the tray menu.
    pub fn last_notified(&self) -> Option<pr_zero_core::domain::pr::PrRef> {
        let last = self
            .last_notified
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match last.as_ref() {
            Some(crate::focus::FocusTarget::PullRequest { pr }) => Some(pr.clone()),
            _ => None,
        }
    }

    pub fn keep_watcher(&self, watcher: RecommendedWatcher) {
        *self
            .watcher
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(watcher);
    }
}

async fn build_deps(
    app: AppHandle,
    data_root: PathBuf,
    config_dir: PathBuf,
) -> Result<Arc<Deps>, AppError> {
    let config = Config::default();
    let layout = DataLayout::new(data_root);
    let path_env = shell_env::login_shell_path()
        .await
        .or_else(|| std::env::var("PATH").ok());
    let store = Arc::new(JsonStore::new(config_dir.clone()));
    // Unreadable settings are reported by the first command that needs them, not here.
    let chosen = pr_zero_core::app::settings::read(store.as_ref()).unwrap_or_default();
    // A path from the settings wins over what the search path offers.
    let tool = |name: &str, chosen: Option<String>| {
        chosen.map(PathBuf::from).unwrap_or_else(|| {
            path_env
                .as_deref()
                .and_then(|path| shell_env::find_tool(name, path))
                .unwrap_or_else(|| PathBuf::from(name))
        })
    };
    let (git, gh) = (tool("git", chosen.git_path), tool("gh", chosen.gh_path));
    let git_host = GitHubHost::new(gh.clone(), path_env.clone()).map_err(AppError::internal)?;
    Ok(Arc::new(Deps {
        git_host: Arc::new(git_host),
        tickets: Arc::new(JiraCli::new(path_env.clone(), &config)),
        vcs: Arc::new(GitCli::new(git, gh, path_env, &config)),
        terminal: Arc::new(PlatformTerminal),
        editor: Arc::new(SystemEditors),
        run_files: Arc::new(FsRunFiles::new(layout.clone())),
        roles: Arc::new(FileCatalog::new(config_dir.clone())),
        store,
        clock: Arc::new(SystemClock),
        run_ids: Arc::new(RandomRunIds),
        notifier: system_notifier(app),
        layout,
        config,
        state_lock: Mutex::new(()),
        inbox_cache: Mutex::new(None),
        details_cache: Mutex::default(),
        drift_cache: Mutex::default(),
    }))
}

/// The platform's own notification API where the plugin's does not show banners.
fn system_notifier(app: AppHandle) -> Arc<dyn Notifier> {
    #[cfg(target_os = "macos")]
    if let Some(notifier) = crate::adapters::notifier_macos::MacNotifier::new() {
        return Arc::new(notifier);
    }
    Arc::new(SystemNotifier::new(app))
}

pub fn run() -> Result<(), StartupError> {
    let ipc = ipc::builder();
    #[cfg(debug_assertions)]
    ipc::export_bindings(&ipc)?;

    let start_in_background = std::env::args().any(|arg| arg == BACKGROUND_FLAG);

    let app = tauri::Builder::default()
        // Must be the first plugin: a second launch only focuses the running app.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::open_main_or_report(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // A login launch stays in the tray: no window until the user asks for one.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![BACKGROUND_FLAG]),
        ))
        .invoke_handler(ipc.invoke_handler())
        .setup(move |app| {
            ipc.mount_events(app);
            let data_root = app.path().home_dir()?.join(DATA_DIR_NAME);
            app.manage(AppState {
                app: app.handle().clone(),
                config_dir: app.path().app_config_dir()?,
                data_root: data_root.clone(),
                deps: OnceCell::new(),
                watcher: Mutex::new(None),
                badge: AtomicU32::new(0),
                focus: PendingFocus::default(),
                inbox_status: Mutex::default(),
                last_notified: Mutex::default(),
                _log: app
                    .path()
                    .app_log_dir()
                    .ok()
                    .and_then(|dir| crate::logging::start(&dir)),
            });
            // These notifications carry no target: a click leads to what the latest one was about.
            let handle = app.handle().clone();
            app.notification().on_action(move |_action| {
                let last = handle
                    .state::<AppState>()
                    .last_notified
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone();
                crate::focus::go(&handle, last);
            })?;
            #[cfg(target_os = "macos")]
            {
                let handle = app.handle().clone();
                crate::adapters::notifier_macos::on_notification_click(move |subject| {
                    crate::focus::go(&handle, crate::focus::FocusTarget::decode(&subject));
                });
            }
            #[cfg(target_os = "macos")]
            crate::app_menu::install(app.handle())?;
            tray::create(app.handle())?;
            if !start_in_background {
                window::open_main(app.handle())?;
            }
            tauri::async_runtime::spawn(background::watch_runs(app.handle().clone(), data_root));
            tauri::async_runtime::spawn(background::poll_inbox(app.handle().clone()));
            tauri::async_runtime::spawn(background::keep_house(app.handle().clone()));
            Ok(())
        })
        .build(tauri::generate_context!())?;

    // The handle is only needed by the macOS arm.
    #[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
    app.run(|app, event| match event {
        // Closing the last window must not quit: background work lives in this process.
        RunEvent::ExitRequested { api, code, .. } if code.is_none() => api.prevent_exit(),
        // A Dock icon click with no window left brings the window back.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => window::open_main_or_report(app),
        _ => {}
    });
    Ok(())
}
