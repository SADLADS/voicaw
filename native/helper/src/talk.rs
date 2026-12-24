//! What the two processes say to each other: always the same program, so it needs no versions.

use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// A message, and bytes too many to be part of it.
pub fn say(to: &mut impl Write, message: &impl Serialize, bytes: &[u8]) -> io::Result<()> {
    let message = postcard::to_stdvec(message).map_err(io::Error::other)?;
    for part in [&message, bytes] {
        to.write_all(&(part.len() as u64).to_le_bytes())?;
        to.write_all(part)?;
    }
    to.flush()
}

pub fn hear<Message: DeserializeOwned>(from: &mut impl Read) -> io::Result<(Message, Vec<u8>)> {
    let mut next = || -> io::Result<Vec<u8>> {
        let mut length = [0; 8];
        from.read_exact(&mut length)?;
        let length = u64::from_le_bytes(length);
        // No more than a big picture at first, in case it isn't true: a process that reads other people's
        // files may be up to no good.
        let mut bytes = Vec::with_capacity(length.min(1 << 26) as usize);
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
