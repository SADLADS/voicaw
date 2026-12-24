//! What the app and `voicaw-decoder` say to each other. They come together, so it needs no versions.
//!
//! The app asks, and the decoder answers; but while it works on an answer it may ask for parts of the file
//! itself ([`Answer::Need`]), which the app answers with the bytes and nothing else.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{About, Size};

/// The first thing said, answered with an [`Answer::Opened`] or a [`Answer::Unreadable`].
#[derive(Serialize, Deserialize)]
pub struct Open {
    /// The file's, in bytes.
    pub size: u64,
    pub graphics_card: bool,
}

/// Then these. The first two get an [`Answer`].
#[derive(Serialize, Deserialize)]
pub enum Request {
    /// The next one, leaving out some of those from before this time.
    Picture {
        from: Duration,
    },
    Sound,
    Seek(Duration),
    /// Pictures from now on at most this big.
    Fit(Size),
}

#[derive(Serialize, Deserialize)]
pub enum Answer {
    Need {
        at: u64,
        length: u32,
    },
    Opened(About),
    Unreadable,
    Picture {
        at: Duration,
        size: Size,
    },
    Sound {
        at: Duration,
    },
    /// Of the pictures or the sound, whichever was asked for.
    End,
}

/// What an [`Answer::Need`] gets.
#[derive(Serialize, Deserialize)]
pub enum Bytes {
    /// As many as asked for, fewer only at the end of the file.
    Here,
    /// Reading it failed.
    Missing,
}
