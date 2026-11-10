//! Composition root: the only place where the app is assembled.

use tauri::RunEvent;

use crate::{ipc, tray, window};

/// Passed by autostart so a login launch stays in the tray.
const BACKGROUND_FLAG: &str = "--background";

#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("tauri: {0}")]
    Tauri(#[from] tauri::Error),
    #[cfg(debug_assertions)]
    #[error(transparent)]
    Bindings(#[from] ipc::BindingsError),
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
            #[cfg(target_os = "macos")]
            crate::app_menu::install(app.handle())?;
            tray::create(app.handle())?;
            if !start_in_background {
                window::open_main(app.handle())?;
            }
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
