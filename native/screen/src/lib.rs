//! Screens and windows to share: which there are, and pictures of one as it changes, already the size and
//! colours a call sends.
//!
//! Windows, and Linux: X11, and PipeWire for what a desktop has asked the person for itself (`voicaw_desktop::screen`), as they
//! all do on Wayland.
#![cfg(any(windows, target_os = "linux"))]

use std::fmt;
use std::time::Duration;

#[cfg(target_os = "linux")]
mod nv12;
#[cfg(target_os = "linux")]
mod pipewire;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod system;
#[cfg(any(windows, test))]
mod told;
#[cfg(target_os = "linux")]
mod watching;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(windows)]
pub use system::{Sharing, can_look_into_games, looks, sources};
#[cfg(target_os = "linux")]
pub use watching::Sharing;
#[cfg(target_os = "linux")]
pub use x11::{looks, sources};

/// Good for as long as it's there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Screen(isize),
    Window(isize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: Id,
    /// A window's title. Screens have none: they're told apart by their place in the list.
    pub name: String,
    /// Whose it is, for sharing its sound as well. 0 for a screen, and for a window that doesn't say.
    pub process: u32,
}

/// What a source looks like in a list to choose from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub picture: Option<Small>,
    /// Of the program whose window it is.
    pub icon: Option<Small>,
}

/// Rows from the top, each pixel blue, green, red and how solid it is.
#[derive(Clone, PartialEq, Eq)]
pub struct Small {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl fmt::Debug for Small {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} x {}", self.width, self.height)
    }
}

/// What to share, and how much of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Pictures aren't higher than this, nor wider than a screen of sixteen to nine is then. Never enlarged.
    pub height: Option<u32>,
    pub per_second: u32,
}

/// NV12: brightness for each pixel, then colour for each four, as blue and red by turns. BT.601, 16 to 235, which
/// is what WebRTC takes a picture to be when nobody says.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    /// Both are even.
    pub width: u32,
    pub height: u32,
    /// `height` rows, each starting `brightness_row` bytes after the last.
    pub brightness: &'a [u8],
    pub brightness_row: usize,
    /// Half as many rows.
    pub colour: &'a [u8],
    pub colour_row: usize,
    /// Making it and fetching it from the graphics card.
    pub took: Duration,
}

#[derive(Debug)]
pub enum Error {
    /// The window's closed, or the screen's gone.
    Gone,
    /// This system can't, or its graphics can't.
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => f.write_str("it's gone"),
            Self::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

/// Why a game's own pictures can't be had. Its window is shared instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unhooked {
    /// It runs as administrator, and we don't.
    Elevated,
    /// It keeps others out, or an antivirus does.
    Blocked,
    /// It draws in a way that can't be shared.
    Unsupported,
    Failed,
    /// They could be, until now: this ends the sharing.
    Lost,
}

/// A picture that doesn't change is given again this often, for those who've just started watching.
const AGAIN: Duration = Duration::from_secs(1);
/// The most there is of a source's picture and of its icon.
const LOOK: (u32, u32) = (384, 216);
const ICON: (u32, u32) = (32, 32);
/// How long the end may take.
const ENDING: Duration = Duration::from_millis(500);

/// The size to send: the same shape, no larger than a screen that's `limit` high, and even.
fn fitted((width, height): (u32, u32), limit: Option<u32>) -> (u32, u32) {
    let smaller = limit.map_or(1_f64, |limit| {
        let (high, wide) = (f64::from(limit), f64::from(limit) * 16. / 9.);
        (high / f64::from(height)).min(wide / f64::from(width)).min(1.)
    });
    let even = |length: u32| ((f64::from(length) * smaller / 2.).round() as u32 * 2).max(2);
    (even(width), even(height))
}

/// The size of the same shape that fits, never larger than it was.
fn small((width, height): (u32, u32), most: (u32, u32)) -> (u32, u32) {
    let across = f64::from(most.0) / f64::from(width);
    let smaller = across.min(f64::from(most.1) / f64::from(height)).min(1.);
    let length = |length: u32| ((f64::from(length) * smaller).round() as u32).max(1);
    (length(width), length(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_small() {
        assert_eq!(small((3840, 2160), LOOK), (384, 216));
        assert_eq!(small((640, 480), LOOK), (288, 216));
        assert_eq!(small((9000, 10), LOOK), (384, 1));
        assert_eq!(small((16, 16), ICON), (16, 16));
    }

    #[test]
    fn fits() {
        assert_eq!(fitted((3840, 2160), Some(1080)), (1920, 1080));
        assert_eq!(fitted((3440, 1440), Some(720)), (1280, 536));
        assert_eq!(fitted((1080, 1920), Some(720)), (406, 720));
        assert_eq!(fitted((800, 601), Some(1080)), (800, 602));
        assert_eq!(fitted((801, 600), None), (802, 600));
        assert_eq!(fitted((1, 1), None), (2, 2));
    }
}
