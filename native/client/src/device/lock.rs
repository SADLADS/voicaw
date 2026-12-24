//! The key that this device's files are encrypted with, and who holds it: Windows, for the person's account; on Linux
//! their keyring, or else a file that only they can read, as today's app keeps all it has.
//!
//! The person's never asked for anything by this: a keyring is only used if it's there and open. Only if it was
//! once, and is locked later, the system may ask for the keyring's own password.

#[cfg(target_os = "linux")]
#[path = "lock/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "lock/windows.rs"]
mod system;

use std::path::Path;

use data_encoding::BASE64;
use zeroize::Zeroizing;

pub use system::Keyring;

use super::{Trouble, files};
use crate::encryption::{Key, random};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeper {
    /// Windows, or the keyring.
    System,
    /// Nobody: it's in a file beside the others.
    File,
}

type Secret = Zeroizing<[u8; 32]>;

/// What's in the file `key`: who has the key, then what's needed to get it, if anything.
const SYSTEM: &str = "v1.system.";
const FILE: &str = "v1.file.";

/// This device's key, or a new one if it has none, or if it's lost for good.
pub(super) fn key(folder: &Path, keyring: &Keyring) -> Result<(Key, Keeper), Trouble> {
    let path = folder.join("key");
    let kept =
        files::read(&path)?.and_then(|kept| String::from_utf8(kept).ok().map(Zeroizing::new));
    if let Some(kept) = kept {
        if let Some(held) = kept.strip_prefix(SYSTEM) {
            if let Some(secret) = keyring.get(folder, held)? {
                return Ok((Key::new(&secret), Keeper::System));
            }
        } else if let Some(secret) = kept.strip_prefix(FILE).and_then(decoded) {
            return Ok((Key::new(&secret), Keeper::File));
        }
    }
    let secret = Zeroizing::new(random());
    let (kept, keeper) = match keyring.hold(folder, &secret) {
        Some(held) => (Zeroizing::new(format!("{SYSTEM}{held}")), Keeper::System),
        None => (
            Zeroizing::new(format!("{FILE}{}", *Zeroizing::new(BASE64.encode(&*secret)))),
            Keeper::File,
        ),
    };
    files::write(&path, kept.as_bytes())?;
    Ok((Key::new(&secret), keeper))
}

fn decoded(text: &str) -> Option<Secret> {
    let bytes = Zeroizing::new(BASE64.decode(text.as_bytes()).ok()?);
    bytes.as_slice().try_into().ok().map(Zeroizing::new)
}
