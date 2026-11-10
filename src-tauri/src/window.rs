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
    window.set_focus()?;
    // A window that already exists behind other apps does not come forward by focus alone.
    #[cfg(target_os = "macos")]
    crate::dock::activate();
    // A window created just now has not seen the current count yet.
    #[cfg(not(target_os = "macos"))]
    {
        let state = app.state::<crate::bootstrap::AppState>();
        set_badge(app, state.badge.load(std::sync::atomic::Ordering::Relaxed));
    }
    Ok(())
}

/// The taskbar badge. It can only be set through a window, so it waits for one.
#[cfg(not(target_os = "macos"))]
pub fn set_badge(app: &AppHandle, count: u32) {
    let Some(window) = app.get_webview_window(MAIN_LABEL) else {
        return;
    };
    let value = (count > 0).then_some(i64::from(count));
    if let Err(error) = window.set_badge_count(value) {
        tracing::warn!("window badge was not updated: {error}");
    }
}

/// For callers that have nowhere to return an error to (tray, second launch).
pub fn open_main_or_report(app: &AppHandle) {
    if let Err(error) = open_main(app) {
        tracing::warn!("failed to open the main window: {error}");
    }
}
