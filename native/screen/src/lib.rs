//! Screens and windows to share: which there are, and pictures of one as it changes, already the size and
//! colours a call sends.
//!
//! Only Windows so far. (Linux comes with calls, step E2 of NATIVE.md.)
#![cfg(windows)]

use std::fmt;
use std::time::Duration;

mod drawing;
mod sharing;
mod sources;

pub use sharing::Sharing;
pub use sources::{Id, Source, sources};

/// What to share, and how much of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Pictures aren't higher than this, and as wide as that makes them. Never enlarged.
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
    /// This Windows can't, or its graphics can't.
    Other(windows::core::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => f.write_str("it's gone"),
            Self::Other(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<windows::core::Error> for Error {
    fn from(error: windows::core::Error) -> Self {
        Self::Other(error)
    }
}
