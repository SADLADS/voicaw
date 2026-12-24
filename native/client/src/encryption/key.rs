//! What everything's encrypted with: AES-256-GCM, with keys made by HKDF-SHA-256.

use aes_gcm::aead::{AeadInOut, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce, Tag};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use super::{Refused, Result, decode, encode, random};

const NONCE: usize = 12;
const TAG: usize = 16;

/// Encrypts and decrypts. Wiped from memory when it's dropped.
#[derive(Clone)]
pub struct Key(Aes256Gcm);

/// 32 bytes from `secret` that are only for `purpose`.
pub(super) fn derive(secret: &[u8], purpose: &str) -> Zeroizing<[u8; 32]> {
    let mut bytes = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(&[0; 32]), secret)
        .expand(purpose.as_bytes(), &mut *bytes)
        .expect("HKDF gives far more than 32 bytes");
    bytes
}

impl Key {
    pub fn new(bytes: &[u8; 32]) -> Self {
        Self(Aes256Gcm::new(bytes.into()))
    }

    /// The key that's made from `secret` for this purpose, and no other.
    pub(super) fn derived(secret: &[u8], purpose: &str) -> Self {
        Self::new(&derive(secret, purpose))
    }

    /// The nonce, then the encrypted text with its tag. It only opens with the same `context`.
    pub(crate) fn seal(&self, context: &str, text: &[u8]) -> Vec<u8> {
        let nonce = random::<NONCE>();
        let mut sealed = Vec::with_capacity(NONCE + text.len() + TAG);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(text);
        let tag = self
            .0
            .encrypt_inout_detached(
                &Nonce::from(nonce),
                context.as_bytes(),
                (&mut sealed[NONCE..]).into(),
            )
            .expect("AES-GCM takes 64 GiB");
        sealed.extend_from_slice(&tag);
        sealed
    }

    /// Opened where it is: no copy of it is left behind.
    pub(crate) fn open(&self, context: &str, mut sealed: Vec<u8>) -> Result<Vec<u8>> {
        let end = sealed.len().checked_sub(TAG).filter(|end| *end >= NONCE).ok_or(Refused)?;
        let nonce: [u8; NONCE] = sealed[..NONCE].try_into().map_err(|_| Refused)?;
        let tag = Tag::try_from(&sealed[end..]).map_err(|_| Refused)?;
        self.0
            .decrypt_inout_detached(
                &Nonce::from(nonce),
                context.as_bytes(),
                (&mut sealed[NONCE..end]).into(),
                &tag,
            )
            .map_err(|_| Refused)?;
        sealed.copy_within(NONCE..end, 0);
        // What's past the end is still in memory, so not a piece of the text.
        sealed[end - NONCE..].fill(0);
        sealed.truncate(end - NONCE);
        Ok(sealed)
    }

    /// The same as text: `version` ("v1."), then base64.
    pub(super) fn seal_as(&self, version: &str, context: &str, text: &[u8]) -> String {
        version.to_owned() + &encode(&self.seal(context, text))
    }

    pub(super) fn open_as(&self, version: &str, context: &str, envelope: &str) -> Result<Vec<u8>> {
        self.open(context, decode(envelope.strip_prefix(version).ok_or(Refused)?)?)
    }
}
