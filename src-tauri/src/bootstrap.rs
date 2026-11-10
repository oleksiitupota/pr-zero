//! Composition root: the only place where the app is assembled.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use notify::RecommendedWatcher;
use pr_zero_core::app::ingest_review::{ingest_review, IngestOutcome};
use pr_zero_core::app::{runs, Deps};
use pr_zero_core::domain::config::Config;
use pr_zero_core::domain::pr::RunId;
use pr_zero_core::domain::run::DataLayout;
use tauri::{AppHandle, Manager, RunEvent};
use tauri_specta::Event;
use tokio::sync::{mpsc, OnceCell};

use crate::adapters::clock::SystemClock;
use crate::adapters::git_cli::GitCli;
use crate::adapters::github::GitHubHost;
use crate::adapters::json_store::JsonStore;
use crate::adapters::role_catalog::FileCatalog;
use crate::adapters::run_files::FsRunFiles;
use crate::adapters::run_ids::RandomRunIds;
use crate::adapters::terminal::PlatformTerminal;
use crate::adapters::{shell_env, watcher};
use crate::ipc::error::AppError;
use crate::ipc::events::RunUpdated;
use crate::{ipc, tray, window};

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
    data_root: PathBuf,
    config_dir: PathBuf,
    deps: OnceCell<Arc<Deps>>,
    /// Kept alive for as long as the app runs.
    watcher: Mutex<Option<RecommendedWatcher>>,
}

impl AppState {
    pub async fn deps(&self) -> Result<Arc<Deps>, AppError> {
        self.deps
            .get_or_try_init(|| build_deps(self.data_root.clone(), self.config_dir.clone()))
            .await
            .cloned()
    }
}

async fn build_deps(data_root: PathBuf, config_dir: PathBuf) -> Result<Arc<Deps>, AppError> {
    let config = Config::default();
    let layout = DataLayout::new(data_root);
    let path_env = shell_env::login_shell_path()
        .await
        .or_else(|| std::env::var("PATH").ok());
    let tool = |name: &str| {
        path_env
            .as_deref()
            .and_then(|path| shell_env::find_tool(name, path))
            .unwrap_or_else(|| PathBuf::from(name))
    };
    let (git, gh) = (tool("git"), tool("gh"));
    let git_host = GitHubHost::new(gh.clone(), path_env.clone()).map_err(AppError::internal)?;
    Ok(Arc::new(Deps {
        git_host: Arc::new(git_host),
        vcs: Arc::new(GitCli::new(git, gh, path_env, &config)),
        terminal: Arc::new(PlatformTerminal),
        run_files: Arc::new(FsRunFiles::new(layout.clone())),
        roles: Arc::new(FileCatalog::new(config_dir.clone())),
        store: Arc::new(JsonStore::new(config_dir)),
        clock: Arc::new(SystemClock),
        run_ids: Arc::new(RandomRunIds),
        layout,
        config,
        state_lock: Mutex::new(()),
    }))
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
        .invoke_handler(ipc.invoke_handler())
        .setup(move |app| {
            ipc.mount_events(app);
            let data_root = app.path().home_dir()?.join(DATA_DIR_NAME);
            app.manage(AppState {
                config_dir: app.path().app_config_dir()?,
                data_root: data_root.clone(),
                deps: OnceCell::new(),
                watcher: Mutex::new(None),
            });
            #[cfg(target_os = "macos")]
            crate::app_menu::install(app.handle())?;
            tray::create(app.handle())?;
            if !start_in_background {
                window::open_main(app.handle())?;
            }
            tauri::async_runtime::spawn(watch_runs(app.handle().clone(), data_root));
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

/// Background work that needs no window: pick up finished runs, now and as they finish.
async fn watch_runs(app: AppHandle, data_root: PathBuf) {
    let state = app.state::<AppState>();
    let deps = match state.deps().await {
        Ok(deps) => deps,
        Err(error) => {
            eprintln!("background work is off: {}", error.message);
            return;
        }
    };
    let (sender, mut receiver) = mpsc::unbounded_channel::<RunId>();

    // File events from before this start are gone, so active runs are checked once directly.
    for run in runs::all(&deps).unwrap_or_default() {
        if run.status.is_active() {
            let _ = sender.send(run.id);
        }
    }
    let on_done = move |run| drop(sender.send(run));
    match watcher::watch_done_files(&data_root.join("runs"), on_done) {
        Ok(handle) => {
            *state
                .watcher
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handle);
        }
        Err(error) => eprintln!("run folders are not watched: {error}"),
    }

    while let Some(run_id) = receiver.recv().await {
        match ingest_review(&deps, &run_id) {
            Ok(IngestOutcome::Ignored) => {}
            Ok(IngestOutcome::Ready | IngestOutcome::Invalid(_)) => {
                if let Err(error) = (RunUpdated { run_id }).emit(&app) {
                    eprintln!("run update was not delivered: {error}");
                }
            }
            // A marker in a folder that is not a known run; nothing to do.
            Err(error) => eprintln!("finished run was not read: {error}"),
        }
    }
}
