//! Native tray icon and menu; no webview involved.

use pr_zero_core::domain::inbox::MenuEntry;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Wry,
};

use crate::focus::{self, FocusTarget};
use crate::{background, window};

const TRAY_ID: &str = "main";
const TOOLTIP: &str = "PR Zero";
const ICON: &[u8] = include_bytes!("../icons/tray-template.png");
const MENU_OPEN: &str = "open";
const MENU_REFRESH: &str = "refresh";
const MENU_SETTINGS: &str = "settings";
const MENU_QUIT: &str = "quit";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(ICON)?)
        .icon_as_template(true)
        .tooltip(TOOLTIP)
        .menu(&menu(app, &[])?)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .build(app)?;
    Ok(())
}

/// Pull requests first, then the fixed entries.
fn menu(app: &AppHandle, entries: &[MenuEntry]) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    for entry in entries {
        let id = FocusTarget::PullRequest {
            pr: entry.pr.clone(),
        }
        .encode();
        menu.append(&MenuItem::with_id(
            app,
            id,
            &entry.label,
            true,
            None::<&str>,
        )?)?;
    }
    if !entries.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    let fixed = [
        (MENU_OPEN, "Open PR Zero"),
        (MENU_REFRESH, "Refresh"),
        (MENU_SETTINGS, "Settings"),
        (MENU_QUIT, "Quit"),
    ];
    for (id, label) in fixed {
        menu.append(&MenuItem::with_id(app, id, label, true, None::<&str>)?)?;
    }
    Ok(menu)
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        MENU_OPEN => window::open_main_or_report(app),
        MENU_QUIT => app.exit(0),
        MENU_SETTINGS => focus::go(app, Some(FocusTarget::Settings)),
        MENU_REFRESH => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                // A failed poll is logged where it happens; the menu has nowhere to show it.
                if let Err(error) = background::refresh_inbox(&app).await {
                    tracing::warn!("refresh from the tray failed: {:?}", error.kind);
                }
            });
        }
        // Anything else is a pull request entry.
        other => focus::go(app, FocusTarget::decode(other)),
    }
}

/// Puts the pull requests that wait for me into the menu.
pub fn set_entries(app: &AppHandle, entries: &[MenuEntry]) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    if let Err(error) = menu(app, entries).and_then(|menu| tray.set_menu(Some(menu))) {
        tracing::warn!("tray menu was not updated: {error}");
    }
}

/// The count next to the icon (macOS) and in the tooltip; nothing at zero.
pub fn set_badge(app: &AppHandle, count: u32) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let title = (count > 0).then(|| count.to_string());
    let tooltip = match count {
        0 => TOOLTIP.to_owned(),
        _ => format!("{TOOLTIP}: {count} waiting"),
    };
    if let Err(error) = tray
        .set_title(title)
        .and_then(|()| tray.set_tooltip(Some(tooltip)))
    {
        tracing::warn!("tray badge was not updated: {error}");
    }
}
