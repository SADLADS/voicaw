//! What this device keeps of who's logged in, so that nobody has to give their password at every start: the login and
//! the keys, in one file, encrypted with a key that the system holds ([`lock`]).
//!
//! Everything here waits for the disk, and [`Device::open`] for the system: not for the window's thread.

pub(crate) mod files;
mod kept;
mod lock;
mod session;
mod small;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub use lock::{Keeper, Keyring};
pub use session::Kept;
pub(crate) use small::Small;

use crate::encryption::Key;
use crate::settings;

#[derive(Debug)]
pub enum Trouble {
    /// The keyring stayed locked, or can't be reached just now. What's kept is still there: to be tried again.
    KeyringLocked,
    Files(io::Error),
}

impl From<io::Error> for Trouble {
    fn from(error: io::Error) -> Self {
        Self::Files(error)
    }
}

pub struct Device {
    folder: PathBuf,
    key: Key,
    keeper: Keeper,
}

impl Device {
    /// `folder`: the app's own.
    pub fn open(folder: &Path, keyring: &Keyring) -> Result<Self, Trouble> {
        files::own_folder(folder)?;
        let (key, keeper) = lock::key(folder, keyring)?;
        Ok(Self { folder: folder.to_owned(), key, keeper })
    }

    /// Forgets all that's sealed here first: for somebody who logs in though the keyring stays locked, or is gone.
    /// Other people's keys too, so whoever's are changed later is taken as they then are.
    pub fn start_again(folder: &Path, keyring: &Keyring) -> Result<Self, Trouble> {
        // The key last, as nothing else opens without it.
        let is_sealed = |name: &OsString| name != "key" && name != settings::FILE;
        for name in files::names(folder)?.filter(is_sealed) {
            files::remove(&folder.join(name))?;
        }
        files::remove(&folder.join("key"))?;
        Self::open(folder, keyring)
    }

    /// Who holds the key, for Settings to say.
    pub fn keeper(&self) -> Keeper {
        self.keeper
    }
}
