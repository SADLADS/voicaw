//! Encrypted files that can be read in parts (v2, every file since 2026-10-08): pieces of 256 KiB, each
//! encrypted alone, so any of it can be downloaded, checked and read without the rest. The format is
//! described in `client/src/services/chunkedAttachment.js`.

mod address;
mod kind;
mod older;
mod reader;
mod reel;
mod remote;
mod sealing;
mod shown;
mod store;
mod upload;
mod uploads;

use std::fmt;
use std::ops::RangeInclusive;

use aes_gcm::aead::{AeadInOut, KeyInit, consts::U12};
use aes_gcm::{Aes256Gcm, Nonce, Tag};
use data_encoding::BASE64URL_NOPAD;
use zeroize::Zeroizing;

pub(crate) use address::safe;
pub use address::{Address, Here};
pub use kind::{is_book, is_pdf, is_sound, kind_of};
pub use older::Whole;
pub use reader::{Fetch, Reader};
pub use reel::Reel;
pub(crate) use remote::Remote;
pub use remote::{Stream, Want, Wanted, wanted};
pub use sealing::Sealer;
pub use shown::{Shown, shown, shown_here};
pub use store::{Failed, Progress, Store, Stored, mark, safe_name};
pub(crate) use upload::put_picture;
pub use upload::{Known, NotSent, Outgoing, Source, largest_file};
pub use uploads::uploads_in;

/// Bytes of the file in each piece but the last.
pub const PIECE: u64 = 256 * 1024;
/// What encrypting adds to each.
const TAG: u64 = 16;
/// Says what a piece is, followed by its number and whether it's the last: so none can be moved or left out.
const CONTEXT: &[u8; 26] = b"voicaw/attachment-chunk/v2";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The key, nonce or size in the file's address can't be right.
    Address,
    /// It isn't what was encrypted: changed, moved, cut short, or another file.
    Damaged,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Address => "the file's address is damaged",
            Self::Damaged => "the file is damaged",
        })
    }
}

impl std::error::Error for Error {}

/// What a file's pieces are encrypted with, and which there are.
struct Pieces {
    cipher: Aes256Gcm,
    nonce: [u8; 12],
    size: u64,
}

impl Pieces {
    /// An empty file still has one, with nothing in it.
    fn count(&self) -> u64 {
        self.size.div_ceil(PIECE).max(1)
    }

    /// What this one's encrypted with, and for. None if there's no such piece.
    fn of(&self, piece: u64) -> Option<(Nonce<U12>, [u8; CONTEXT.len() + 5])> {
        let last = self.count() - 1;
        let number = u32::try_from(piece).ok().filter(|_| piece <= last)?.to_be_bytes();
        let mut nonce = self.nonce;
        nonce[8..].iter_mut().zip(number).for_each(|(byte, of_number)| *byte ^= of_number);
        let mut context = [0; CONTEXT.len() + 5];
        context[..CONTEXT.len()].copy_from_slice(CONTEXT);
        context[CONTEXT.len()..][..4].copy_from_slice(&number);
        context[CONTEXT.len() + 4] = u8::from(piece == last);
        Some((nonce.into(), context))
    }
}

/// Pieces are numbered in 32 bits.
const MOST: u64 = PIECE * u32::MAX as u64;

/// What opens a file.
pub struct Opener(Pieces);

impl Opener {
    /// From the key and nonce in the file's address, and its size before it was encrypted.
    pub fn new(key: &str, nonce: &str, size: u64) -> Result<Self, Error> {
        let decoded =
            |text: &str| BASE64URL_NOPAD.decode(text.as_bytes()).map_err(|_| Error::Address);
        let key = Zeroizing::new(decoded(key)?);
        if size > MOST {
            return Err(Error::Address);
        }
        Ok(Self(Pieces {
            cipher: Aes256Gcm::new_from_slice(&key).map_err(|_| Error::Address)?,
            nonce: decoded(nonce)?.try_into().map_err(|_| Error::Address)?,
            size,
        }))
    }

    pub fn size(&self) -> u64 {
        self.0.size
    }

    fn pieces(&self) -> u64 {
        self.0.count()
    }

    fn stored_size(&self) -> u64 {
        self.0.size + self.0.count() * TAG
    }

    fn stored_length(&self, piece: u64) -> u64 {
        (self.0.size - piece * PIECE).min(PIECE) + TAG
    }

    /// Where these pieces are in the stored file.
    fn stored(&self, pieces: &RangeInclusive<u64>) -> RangeInclusive<u64> {
        let from = |piece| piece * (PIECE + TAG);
        from(*pieces.start())..=from(*pieces.end()) + self.stored_length(*pieces.end()) - 1
    }

    /// Checks and decrypts one stored piece where it is, leaving only the file's own bytes.
    fn open(&self, piece: u64, stored: &mut Vec<u8>) -> Result<(), Error> {
        let (nonce, context) = self.0.of(piece).ok_or(Error::Damaged)?;
        if stored.len() as u64 != self.stored_length(piece) {
            return Err(Error::Damaged);
        }
        let text = stored.len() - TAG as usize;
        let tag = Tag::try_from(&stored[text..]).map_err(|_| Error::Damaged)?;
        self.0
            .cipher
            .decrypt_inout_detached(&nonce, &context, (&mut stored[..text]).into(), &tag)
            .map_err(|_| Error::Damaged)?;
        stored.truncate(text);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
