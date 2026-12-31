//! End-to-end encryption: the formats of today's app (`encryptionService.js`, `groupCrypto.js`,
//! `linkPreviewCrypto.js`, `postQuantum.js` in `client/src/services`), byte for byte. They're described
//! there; `vectors/` holds this and today's app to the same answers, both ways.
//!
//! The mathematics is RustCrypto's. Everything here is quick except [`safety_number`] and [`password`].
//! Anything that isn't exactly right is [`Refused`], and nothing says why: it's all the same to who sent it.

mod account;
mod direct;
mod group;
mod header;
mod hybrid;
mod json;
mod key;
mod own;
pub mod password;
mod previews;
mod reaction;
mod recovery;
#[cfg(test)]
mod tests;

pub use account::{
    Backup, EncryptionKey, IdentityKey, PublicKeys, safety_number, verify_encryption_key,
};
pub use direct::Conversation;
pub use group::{
    Change, EpochKey, KeyCopy, Log, LogEntry, MAX_MEMBERS, MAX_NAME, Name, NewName, Opened,
    Picture, Record, Signature, SignedName, clean_name, new_record,
};
pub use header::{Links, Row, Sent, copies};
pub use hybrid::{PostQuantumPublic, PostQuantumSecrets, Wrapping, epoch_context, kem_key_hash};
pub use key::Key;
pub use own::{EmojiUsage, OwnKeys, OwnPurpose};
pub use previews::{Embed, Kind, Media, links_in};
pub(crate) use previews::{as_read, from_server};
pub use recovery::RecoveryCode;

use std::borrow::Cow;
use std::fmt;
use std::sync::LazyLock;

use data_encoding::{BASE64, Encoding, Specification, Translate};

/// It isn't what it should be: made with another key, changed, moved, or in a format this app doesn't know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("it can't be opened with this key")
    }
}

impl std::error::Error for Refused {}

pub type Result<T, E = Refused> = std::result::Result<T, E>;

/// New random bytes from the system.
pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    fill(&mut bytes);
    bytes
}

/// A new random id, as the server's ids are written.
pub fn uuid() -> String {
    let mut id = random::<16>();
    // It says that it's random.
    id[6] = id[6] & 0x0f | 0x40;
    id[8] = id[8] & 0x3f | 0x80;
    let mut hex = data_encoding::HEXLOWER.encode(&id);
    for at in [20, 16, 12, 8] {
        hex.insert(at, '-');
    }
    hex
}

fn fill(bytes: &mut [u8]) {
    // Without them nothing can be kept secret, so nothing may go on.
    getrandom::fill(bytes).expect("the system gives random bytes");
}

fn encode(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}

/// Exactly what today's app takes (`atob`, after some padding): either alphabet, with or without padding, and spaces.
/// Records that others signed have such text in them, and both apps have to say the same of those.
pub(crate) fn decode(text: &str) -> Result<Vec<u8>> {
    static EITHER: LazyLock<Encoding> = LazyLock::new(|| {
        let mut either = Specification::new();
        either.symbols.push_str("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/");
        either.translate = Translate { from: "-_".into(), to: "+/".into() };
        either.check_trailing_bits = false;
        either.encoding().expect("it's an alphabet")
    });
    let added = text.len().wrapping_neg() % 4;
    let mut symbols = Cow::Borrowed(text.as_bytes());
    if symbols.iter().any(u8::is_ascii_whitespace) {
        symbols.to_mut().retain(|byte| !byte.is_ascii_whitespace());
    }
    let end = symbols.iter().rposition(|byte| *byte != b'=').map_or(0, |last| last + 1);
    let padding = symbols.len() - end + added;
    if padding > 2 || padding > 0 && !(end + padding).is_multiple_of(4) {
        return Err(Refused);
    }
    EITHER.decode(&symbols[..end]).map_err(|_| Refused)
}

/// The same, of exactly this many bytes.
fn decode_exact<const N: usize>(text: &str) -> Result<[u8; N]> {
    let bytes = zeroize::Zeroizing::new(decode(text)?);
    bytes.as_slice().try_into().map_err(|_| Refused)
}

/// What JavaScript takes for a space, so that both apps cut text at the same places.
pub(crate) fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\u{85}' || c == '\u{feff}'
}

fn or_empty(value: Option<i64>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}

/// Text from another device. What isn't UTF-8 becomes the sign for that, as in a browser.
fn text(bytes: Vec<u8>) -> String {
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|broken| String::from_utf8_lossy(broken.as_bytes()).into_owned());
    text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text)
}
