//! Opens the agent in a terminal window the user sees. The app never reads or writes that terminal.

pub mod linux;
pub mod macos;
mod posix;
pub mod windows;

#[cfg(target_os = "linux")]
pub use linux::LinuxTerminal as PlatformTerminal;
#[cfg(target_os = "macos")]
pub use macos::MacTerminal as PlatformTerminal;
#[cfg(target_os = "windows")]
pub use windows::WindowsTerminal as PlatformTerminal;
