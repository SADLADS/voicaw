//! The icon in the tray, and what's unread on it and on the taskbar.

use std::io;
use std::sync::Arc;

use crate::App;

#[cfg(target_os = "linux")]
#[path = "tray/linux.rs"]
mod shown;
#[cfg(windows)]
#[path = "tray/windows.rs"]
mod shown;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// With, on Wayland, what lets the window come to the front.
    Open(Option<String>),
    Quit,
}

/// What its menu says, in their language.
#[derive(Clone, Debug)]
pub struct Words {
    pub open: String,
    pub quit: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    /// Shown as a number where there's room for one.
    pub count: u32,
    pub dot: bool,
    /// What the icon says when it's pointed at.
    pub label: String,
}

enum Command {
    Unread(Unread),
    Window(Option<SystemWindow>),
}

/// The app's window as the system knows it.
#[derive(Clone, Copy, Debug)]
pub enum SystemWindow {
    #[cfg(target_os = "linux")]
    X11(u32),
    #[cfg(windows)]
    Windows(isize),
}

type OnAsked = Arc<dyn Fn(Asked) + Send + Sync>;

pub struct Tray(shown::Commands);

impl Tray {
    /// `asked` is called on another thread. Where there's no tray, it's there as soon as there is one.
    pub fn new(
        app: App,
        words: Words,
        asked: impl Fn(Asked) + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Ok(Self(shown::start(app, words, Arc::new(asked))?))
    }

    pub fn set_unread(&self, unread: Unread) {
        self.0.send(Command::Unread(unread));
    }

    /// The window, each time there's another: what's unread shows on its button in the taskbar too.
    pub fn set_window(&self, window: Option<SystemWindow>) {
        self.0.send(Command::Window(window));
    }
}
