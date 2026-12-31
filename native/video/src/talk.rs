//! What the app and `voicaw-decoder` say to each other. They come together, so it needs no versions.
//!
//! The app asks, and the decoder answers; but while it works on an answer it may ask for parts of the file
//! itself ([`Answer::Need`]), which the app answers with the bytes and nothing else.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{About, Pieces, Size};

/// The first thing said, with how many bytes the file has. Answered with an [`Answer::Opened`] or
/// [`Answer::Drawing`], or an [`Answer::Unreadable`].
#[derive(Serialize, Deserialize)]
pub enum Open {
    /// Or a sound.
    Video { size: u64, graphics_card: bool },
    /// One in pieces, of MPEG-TS, starting with the one that has this time.
    Pieces { pieces: Pieces, from: Duration, graphics_card: bool },
    /// An AVIF picture. It's asked for each [`Request::Picture`], and begins again after the [`Answer::End`].
    Drawing { size: u64 },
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
    /// `times`: how often they're shown, if not for ever.
    Drawing {
        frames: u32,
        times: Option<u32>,
    },
    Frame {
        natural: Size,
        size: Size,
        lasts: Duration,
    },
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
    /// As many as asked for, fewer only at the end of the file or the piece.
    Here,
    /// Reading it failed.
    Missing,
}
