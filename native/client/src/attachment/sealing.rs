//! Encrypting a file to send, a part at a time: a big one is never in memory whole.

use std::io::{self, Read};

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit};
use data_encoding::BASE64URL_NOPAD;
use zeroize::Zeroizing;

use super::{MOST, PIECE, Pieces, TAG, Whole};
use crate::encryption::random;

/// Encrypts a file and its smaller picture, with a key of their own.
pub struct Sealer {
    pieces: Pieces,
    key: Zeroizing<[u8; 32]>,
}

impl Sealer {
    /// For a file of this many bytes. None if it's far too big for anybody.
    pub fn new(size: u64) -> Option<Self> {
        let key = Zeroizing::new(random::<32>());
        let pieces = Pieces { cipher: Aes256Gcm::new((&*key).into()), nonce: random(), size };
        (size <= MOST).then_some(Self { pieces, key })
    }

    /// As it goes in the file's address.
    pub fn key(&self) -> String {
        BASE64URL_NOPAD.encode(&*self.key)
    }

    pub fn nonce(&self) -> String {
        BASE64URL_NOPAD.encode(&self.pieces.nonce)
    }

    /// How many bytes there are to store.
    pub fn stored_size(&self) -> u64 {
        self.pieces.size + self.pieces.count() * TAG
    }

    pub fn pieces(&self) -> u64 {
        self.pieces.count()
    }

    /// The next piece of `file`, encrypted, at the end of `stored`. They're to be asked for in turn, from 0.
    /// An error if the file's shorter than it was.
    pub fn seal(&self, piece: u64, file: &mut impl Read, stored: &mut Vec<u8>) -> io::Result<()> {
        let (nonce, context) = self.pieces.of(piece).ok_or(io::ErrorKind::InvalidInput)?;
        let length = (self.pieces.size - piece * PIECE).min(PIECE);
        let start = stored.len();
        stored.reserve((length + TAG) as usize);
        if file.by_ref().take(length).read_to_end(stored)? as u64 != length {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let text = (&mut stored[start..]).into();
        let tag = self.pieces.cipher.encrypt_inout_detached(&nonce, &context, text);
        stored.extend_from_slice(&tag.map_err(io::Error::other)?);
        Ok(())
    }

    /// A smaller picture of it.
    pub fn seal_poster(&self, picture: &[u8]) -> Vec<u8> {
        Whole::Poster.seal(&self.key, picture)
    }
}
