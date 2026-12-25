//! The recovery code: 25 random characters that open a second copy of the keys when the password's lost.

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::account::Backup;
use super::key::{Key, derive};
use super::{Refused, Result, encode, is_space, random};

const BACKUP_PURPOSE: &str = "voicaw/recovery-backup/v1";
const PROOF_PURPOSE: &str = "voicaw/recovery-auth/v1";
/// Crockford's base32: none that look alike.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LENGTH: usize = 25;

#[derive(Clone)]
pub struct RecoveryCode(Zeroizing<String>);

impl RecoveryCode {
    pub fn new() -> Self {
        let bytes = Zeroizing::new(random::<LENGTH>());
        // 256 is a multiple of 32: every letter's as likely.
        let letters = bytes.iter().map(|byte| char::from(LETTERS[usize::from(byte & 31)]));
        Self(Zeroizing::new(letters.collect()))
    }

    /// As it's typed: in either case, with or without dashes, and O for 0 or I and L for 1. None if it can't be one.
    pub fn read(typed: &str) -> Option<Self> {
        let mut code = Zeroizing::new(String::with_capacity(LENGTH));
        for letter in typed.chars().filter(|c| !is_space(*c) && *c != '-') {
            let letter = match letter.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                letter => letter,
            };
            if code.len() == LENGTH || !letter.is_ascii() || !LETTERS.contains(&(letter as u8)) {
                return None;
            }
            code.push(letter);
        }
        (code.len() == LENGTH).then_some(Self(code))
    }

    /// For the person to write down, in groups of five.
    pub fn shown(&self) -> Zeroizing<String> {
        let mut shown = Zeroizing::new(String::with_capacity(LENGTH + 4));
        for (at, letter) in self.0.chars().enumerate() {
            if at > 0 && at % 5 == 0 {
                shown.push('-');
            }
            shown.push(letter);
        }
        shown
    }

    /// The code without its dashes.
    pub fn plain(&self) -> &str {
        &self.0
    }

    /// What shows the server that somebody has the code, without giving it.
    pub fn proof(&self) -> String {
        encode(&*derive(self.0.as_bytes(), PROOF_PURPOSE))
    }

    /// What the server keeps to check a proof.
    pub fn verifier(&self) -> String {
        encode(&Sha256::digest(*derive(self.0.as_bytes(), PROOF_PURPOSE)))
    }

    fn key(&self) -> Key {
        Key::derived(self.0.as_bytes(), BACKUP_PURPOSE)
    }

    pub fn seal(&self, keys: &Backup) -> String {
        keys.seal_with(&self.key(), BACKUP_PURPOSE)
    }

    pub fn open(&self, backup: &str) -> Result<Backup, Refused> {
        Backup::open_with(&self.key(), BACKUP_PURPOSE, backup)
    }
}

impl Default for RecoveryCode {
    fn default() -> Self {
        Self::new()
    }
}
