//! Native tray icon and menu; no webview involved.

use pr_zero_core::domain::inbox::{MenuEntry, Waiting};
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Wry,
};

use crate::focus::{self, FocusTarget};
use crate::{background, tray_icon, window};

const TRAY_ID: &str = "main";
const TOOLTIP: &str = "PR Zero";
/// A monochrome shape the macOS menu bar tints by itself; elsewhere the coloured icon.
const TEMPLATE_ICON: &[u8] = include_bytes!("../icons/tray-template.png");
const COLOUR_ICON: &[u8] = include_bytes!("../icons/32x32.png");
/// The macOS menu bar shows text next to the icon; other trays need the count on the icon itself.
const TEXT_NEXT_TO_ICON: bool = cfg!(target_os = "macos");
const MENU_OPEN: &str = "open";
const MENU_REFRESH: &str = "refresh";
const MENU_SETTINGS: &str = "settings";
const MENU_QUIT: &str = "quit";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(base_icon()?)
        .icon_as_template(TEXT_NEXT_TO_ICON)
        .tooltip(TOOLTIP)
        .menu(&menu(app, &[])?)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .build(app)?;
    Ok(())
}

fn base_icon() -> tauri::Result<Image<'static>> {
    Image::from_bytes(if TEXT_NEXT_TO_ICON {
        TEMPLATE_ICON
    } else {
        COLOUR_ICON
    })
}

/// The icon with the count painted on.
fn counted_icon(count: u32) -> tauri::Result<Image<'static>> {
    let base = base_icon()?;
    let (width, height) = (base.width(), base.height());
    // Icon sizes are tiny; a size that does not fit is left to the painter to refuse.
    let size = |pixels: u32| usize::try_from(pixels).unwrap_or(0);
    let pixels = tray_icon::with_count(base.rgba(), size(width), size(height), count);
    Ok(Image::new_owned(pixels, width, height))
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

/// The count next to the icon or painted on it, and the breakdown in the tooltip.
pub fn set_badge(app: &AppHandle, waiting: Waiting) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let count = waiting.requested.saturating_add(waiting.updated);
    let shown = if TEXT_NEXT_TO_ICON {
        tray.set_title((count > 0).then(|| count.to_string()))
    } else {
        counted_icon(count).and_then(|icon| tray.set_icon(Some(icon)))
    };
    if let Err(error) = shown.and_then(|()| tray.set_tooltip(Some(tooltip(waiting)))) {
        tracing::warn!("tray badge was not updated: {error}");
    }
}

fn tooltip(waiting: Waiting) -> String {
    if waiting.requested == 0 && waiting.updated == 0 {
        return TOOLTIP.to_owned();
    }
    format!(
        "{TOOLTIP}: {} waiting for review, {} updated after review",
        waiting.requested, waiting.updated
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tooltip_breaks_the_count_down() {
        let waiting = |requested, updated| Waiting { requested, updated };
        assert_eq!(tooltip(waiting(0, 0)), "PR Zero");
        assert_eq!(
            tooltip(waiting(2, 1)),
            "PR Zero: 2 waiting for review, 1 updated after review"
        );
    }

    #[test]
    fn both_icons_take_a_painted_count() {
        for bytes in [TEMPLATE_ICON, COLOUR_ICON] {
            let base = Image::from_bytes(bytes).expect("icon");
            let size = |pixels: u32| usize::try_from(pixels).expect("small");
            let painted =
                tray_icon::with_count(base.rgba(), size(base.width()), size(base.height()), 3);
            assert_ne!(painted, base.rgba(), "the count is visible");
            assert_eq!(painted.len(), base.rgba().len());
        }
    }
}
