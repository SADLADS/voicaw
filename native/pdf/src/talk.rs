//! What the two processes say to each other: always the same program, so it needs no versions.

use serde::{Deserialize, Serialize};

use crate::{Part, Size};

/// The first thing said, with the PDF. After it, a [`Request`] at a time.
#[derive(Serialize, Deserialize)]
pub(crate) struct Open {
    pub password: String,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Opened {
    Pages(Vec<Size>),
    NeedsPassword,
    Unreadable,
    TooManyPages,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Request {
    /// Answered with the pixels.
    Draw(Part),
    /// Answered with a page's `(Text, Vec<Link>)`.
    Read(usize),
    /// Answered with a `Vec<Heading>`.
    Contents,
}
