#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod adapters;
#[cfg(target_os = "macos")]
mod app_menu;
mod background;
mod bootstrap;
#[cfg(target_os = "macos")]
mod dock;
mod focus;
mod ipc;
mod logging;
mod tray;
mod tray_icon;
mod window;

fn main() {
    bootstrap::run().expect("PR Zero failed to start");
}
