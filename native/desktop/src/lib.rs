//! What the app does outside its window: notifications, the tray, keyboard shortcuts, and being the only one.
//!
//! None of it waits on the window's thread: each has a thread of its own and is only told what to do.

pub mod awake;
pub mod files;
pub mod games;
pub mod idle;
pub mod keyboard;
pub mod keys;
pub mod motion;
pub mod notifications;
pub mod only;
pub mod over;
#[cfg(windows)]
pub mod pointer;
#[cfg(target_os = "linux")]
pub mod screen;
pub mod tray;

mod icon;
#[cfg(windows)]
mod message_window;
#[cfg(target_os = "linux")]
mod portal;

/// Where notifications are shown.
#[derive(Clone, Debug)]
pub enum Place {
    /// On Linux, whatever the desktop shows them with.
    Desktop,
    /// Another D-Bus than the desktop's, by its address.
    #[cfg(target_os = "linux")]
    Bus(String),
}

/// Who they're from.
#[derive(Clone, Debug)]
pub struct App {
    /// What the system knows it by: on Linux the name of its .desktop file, on Windows its AppUserModelID.
    pub id: String,
    pub name: String,
}

/// Rows from the top, each pixel red, green, blue and how solid it is.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} x {}", self.width, self.height)
    }
}
