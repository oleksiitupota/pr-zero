//! Native tray icon and menu; no webview involved.

use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle,
};

use crate::window;

const TRAY_ID: &str = "main";
const TOOLTIP: &str = "PR Zero";
const ICON: &[u8] = include_bytes!("../icons/tray-template.png");
const MENU_OPEN: &str = "open";
const MENU_QUIT: &str = "quit";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "Open PR Zero", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(ICON)?)
        .icon_as_template(true)
        .tooltip(TOOLTIP)
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => window::open_main_or_report(app),
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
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
