//! App-level macOS calls: the Dock badge (works with no window open) and coming to the front.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use objc2_foundation::NSString;
use tauri::AppHandle;

/// Brings the app in front of other apps. Must be called on the main thread.
pub fn activate() {
    if let Some(main_thread) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main_thread).activate();
    }
}

/// Shows the count on the Dock icon; nothing at zero.
pub fn set_badge(app: &AppHandle, count: u32) {
    let label = (count > 0).then(|| count.to_string());
    // The Dock tile belongs to the main thread.
    let scheduled = app.run_on_main_thread(move || {
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        let text = label.as_deref().map(NSString::from_str);
        NSApplication::sharedApplication(main_thread)
            .dockTile()
            .setBadgeLabel(text.as_deref());
    });
    if let Err(error) = scheduled {
        tracing::warn!("Dock badge was not updated: {error}");
    }
}
