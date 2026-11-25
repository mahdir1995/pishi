//! System-wide input listening. Each platform backend runs on its own thread,
//! does the bare minimum inside the OS hook (map code -> &'static str, send
//! on a channel) and never stores or logs what was typed.

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    /// layout key name (physical position), pressed or released, and the character it
    /// produces in the active keyboard language (key-down only; never stored)
    Key { name: &'static str, down: bool, ch: Option<char> },
    /// 0 = left, 1 = right, 2 = middle
    Button { button: u8, down: bool },
    /// vertical wheel direction: -1 / 1
    Scroll { dir: i8 },
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{cursor_physical, start};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{cursor_physical, start};

#[cfg(not(any(target_os = "macos", windows)))]
pub fn start(_tx: std::sync::mpsc::Sender<InputEvent>) {
    eprintln!("pishi: global input is only implemented for macOS and Windows");
}

/// Cursor position in the same physical-pixel space as the window position.
#[cfg(not(any(target_os = "macos", windows)))]
pub fn cursor_physical(_scale: f64) -> Option<(f64, f64)> {
    None
}
