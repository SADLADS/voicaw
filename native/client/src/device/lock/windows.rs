//! Windows encrypts it for the person's account: nobody else's, and on no other computer, can open it.

// Calls to Windows with memory that's ours, and with memory of its own that's given back to it.
#![allow(unsafe_code)]

use std::path::Path;
use std::ptr;

use data_encoding::BASE64;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::Result;
use zeroize::{Zeroize, Zeroizing};

use super::{Secret, Trouble};

/// There's always one.
pub struct Keyring;

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    // It's only read, though it says `mut`.
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
}

/// Copies what Windows made, and wipes and frees its own.
///
/// # Safety
/// `made` is what a call that worked gave.
unsafe fn taken(made: CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
    if made.pbData.is_null() {
        return Zeroizing::default();
    }
    // SAFETY: Windows made it this long, and it's nobody else's.
    let bytes = unsafe { std::slice::from_raw_parts_mut(made.pbData, made.cbData as usize) };
    let copy = Zeroizing::new(bytes.to_vec());
    bytes.zeroize();
    // SAFETY: it's freed once, and not used again.
    unsafe { LocalFree(Some(HLOCAL(made.pbData.cast()))) };
    copy
}

fn protect(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (given, mut made) =
        (blob(bytes), CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() });
    // SAFETY: `given` lives until it's done, and `made` is taken once.
    unsafe {
        CryptProtectData(&given, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut made)?;
        Ok(taken(made))
    }
}

fn unprotect(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (given, mut made) =
        (blob(bytes), CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() });
    // SAFETY: as above.
    unsafe {
        CryptUnprotectData(&given, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut made)?;
        Ok(taken(made))
    }
}

impl Keyring {
    /// None if Windows can't open it: another account's, or the password was reset by somebody else.
    #[expect(clippy::unnecessary_wraps, reason = "on Linux it can fail")]
    pub(super) fn get(&self, _: &Path, held: &str) -> std::result::Result<Option<Secret>, Trouble> {
        let held = BASE64.decode(held.as_bytes()).ok();
        let key = held.and_then(|held| unprotect(&held).ok());
        Ok(key.and_then(|key| key.as_slice().try_into().ok().map(Zeroizing::new)))
    }

    pub(super) fn hold(&self, _: &Path, key: &Secret) -> Option<String> {
        protect(&**key).ok().map(|held| BASE64.encode(&held))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_opens_only_what_it_made() {
        let (keyring, folder) = (Keyring, Path::new(""));
        let key = Zeroizing::new([7; 32]);
        let held = keyring.hold(folder, &key).unwrap();
        assert_eq!(keyring.get(folder, &held).unwrap(), Some(key));
        assert_eq!(keyring.get(folder, &BASE64.encode(&[7; 200])).unwrap(), None);
    }
}
