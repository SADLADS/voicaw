//! Windows.Graphics.Capture, and the graphics card for sizes and colours.

mod drawing;
mod looks;
mod sharing;
mod sources;

pub use looks::looks;
pub use sharing::Sharing;
pub use sources::sources;

use crate::Error;

impl From<windows::core::Error> for Error {
    fn from(error: windows::core::Error) -> Self {
        Self::Other(error.to_string())
    }
}
