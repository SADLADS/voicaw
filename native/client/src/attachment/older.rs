//! Files in one piece: older ones (videos from before 2026-10-01, all others from before 2026-10-08), and the
//! smaller pictures of every one.

use data_encoding::BASE64URL_NOPAD;
use zeroize::Zeroizing;

use super::Error;
use crate::encryption::Key;

/// Which it is, so that none passes for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    /// An older file itself.
    File,
    /// An older file's smaller picture.
    Thumbnail,
    /// A newer one's.
    Poster,
}

impl Whole {
    fn context(self) -> &'static str {
        match self {
            Self::File => "",
            Self::Thumbnail => "voicaw/attachment-thumbnail/v1",
            Self::Poster => "voicaw/attachment-poster/v2",
        }
    }

    /// `key`: from the file's address.
    pub fn open(self, key: &str, stored: Vec<u8>) -> Result<Vec<u8>, Error> {
        let key =
            Zeroizing::new(BASE64URL_NOPAD.decode(key.as_bytes()).map_err(|_| Error::Address)?);
        let key = Key::new(key.as_slice().try_into().map_err(|_| Error::Address)?);
        key.open(self.context(), stored).map_err(|_| Error::Damaged)
    }

    pub(super) fn seal(self, key: &[u8; 32], bytes: &[u8]) -> Vec<u8> {
        Key::new(key).seal(self.context(), bytes)
    }
}
