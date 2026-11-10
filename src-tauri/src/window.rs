//! The main window is created on demand and destroyed on close (RAM budget).

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const MAIN_LABEL: &str = "main";
const TITLE: &str = "PR Zero";
const SIZE: (f64, f64) = (980.0, 700.0);
const MIN_SIZE: (f64, f64) = (640.0, 480.0);

pub fn open_main(app: &AppHandle) -> tauri::Result<()> {
    let window = match app.get_webview_window(MAIN_LABEL) {
        Some(existing) => existing,
        None => WebviewWindowBuilder::new(app, MAIN_LABEL, WebviewUrl::App("index.html".into()))
            .title(TITLE)
            .inner_size(SIZE.0, SIZE.1)
            .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
            .build()?,
    };
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

/// For callers that have nowhere to return an error to (tray, second launch).
pub fn open_main_or_report(app: &AppHandle) {
    if let Err(error) = open_main(app) {
        eprintln!("failed to open the main window: {error}");
    }
}
