//! What the two processes say to each other: always the same program, so it needs no versions.

use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::Size;

/// The first thing said, with the PDF. After it, a [`crate::Part`] at a time, answered with its pixels.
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

/// A message, and bytes too many to be part of it.
pub(crate) fn say(to: &mut impl Write, message: &impl Serialize, bytes: &[u8]) -> io::Result<()> {
    let message = postcard::to_stdvec(message).map_err(io::Error::other)?;
    for part in [&message, bytes] {
        to.write_all(&(part.len() as u64).to_le_bytes())?;
        to.write_all(part)?;
    }
    to.flush()
}

pub(crate) fn hear<Message: DeserializeOwned>(
    from: &mut impl Read,
) -> io::Result<(Message, Vec<u8>)> {
    let mut next = || -> io::Result<Vec<u8>> {
        let mut length = [0; 8];
        from.read_exact(&mut length)?;
        let length = u64::from_le_bytes(length);
        // Not all at once in case it isn't true: what's drawing may be up to no good.
        let mut bytes = Vec::with_capacity(length.min(1 << 24) as usize);
        from.take(length).read_to_end(&mut bytes)?;
        if bytes.len() as u64 == length {
            Ok(bytes)
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    };
    let (message, bytes) = (next()?, next()?);
    Ok((postcard::from_bytes(&message).map_err(io::Error::other)?, bytes))
}
