//! A window over whatever else is on the screen, a game that fills it too: the overlay's. What opens windows
//! can't ask for this itself.

use std::io;

#[cfg(target_os = "linux")]
#[path = "over/x11.rs"]
mod system;
#[cfg(windows)]
#[path = "over/windows.rs"]
mod system;

use crate::tray::SystemWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// Clicks go to what's under it, and it never has the keyboard.
    Through,
    /// It has the mouse and the keyboard, which goes back to who had it once the window's gone.
    Takes,
}

/// In the screen's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// To be dropped before the window's closed.
pub struct Over(system::Over);

impl Over {
    /// The window isn't shown yet: from the first moment it's where it belongs, and lets clicks through.
    pub fn show(window: SystemWindow, touch: Touch, place: Place) -> io::Result<Self> {
        system::Over::show(window, touch, place).map(Self)
    }

    pub fn place(&self, place: Place) -> io::Result<()> {
        self.0.place(place)
    }
}
