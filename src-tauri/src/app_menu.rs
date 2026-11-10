//! macOS menu bar: the stock menu, with a Quit that really exits.

use tauri::{
    menu::{Menu, MenuItem},
    AppHandle,
};

const MENU_QUIT: &str = "app-quit";
const QUIT_LABEL: &str = "Quit PR Zero";
const QUIT_SHORTCUT: &str = "CmdOrCtrl+Q";

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::default(app)?;
    // The stock Quit only asks to exit, which is refused to keep the app alive without windows.
    if let Some(app_submenu) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        if let Some(stock_quit) = app_submenu.items()?.last() {
            if let Some(stock_quit) = stock_quit.as_predefined_menuitem() {
                app_submenu.remove(stock_quit)?;
            }
        }
        let quit = MenuItem::with_id(app, MENU_QUIT, QUIT_LABEL, true, Some(QUIT_SHORTCUT))?;
        app_submenu.append(&quit)?;
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id().as_ref() == MENU_QUIT {
            app.exit(0);
        }
    });
    Ok(())
}
