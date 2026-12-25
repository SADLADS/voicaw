//! Copies of chats on this device: one to read without a connection ([`Offline`]), and one to search ([`Search`]). Each
//! is a file of its own, so that turning one off deletes it. What's in them is sealed with the device's key; which chat
//! something's of, its id and its times aren't, as the server knows them anyway.

mod offline;
mod search;

use std::fs;
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use redb::{Builder, Database, DatabaseError, ReadTransaction, ReadableDatabase, WriteTransaction};

pub use offline::{Following, Offline};
pub use search::{Found, HAS, Hits, Search, Wanted};

use super::{Result, Trouble};
use crate::device::Device;
use crate::server::Place;

/// The system keeps what's been read in memory too.
const MEMORY: usize = 4 << 20;

impl From<redb::Error> for Trouble {
    fn from(error: redb::Error) -> Self {
        let error = match error {
            redb::Error::Io(error) => error,
            other => io::Error::other(other.to_string()),
        };
        Self::Device(error.into())
    }
}

/// A file of one copy.
struct Store {
    device: Arc<Device>,
    path: PathBuf,
    is_on: AtomicBool,
    /// Opened when it's first needed. Held while it's used, so that it's never deleted meanwhile.
    open: RwLock<Option<Database>>,
}

impl Store {
    fn new(device: &Arc<Device>, name: &str, place: &Place, me: i64, is_on: bool) -> Self {
        let path = device.path_of(&device.file_of(name, place, me));
        Self { device: device.clone(), path, is_on: is_on.into(), open: RwLock::default() }
    }

    fn is_on(&self) -> bool {
        self.is_on.load(Ordering::Acquire)
    }

    /// Turned off, all of it's deleted, and nothing's kept any more.
    fn set_on(&self, is_on: bool) -> io::Result<()> {
        self.is_on.store(is_on, Ordering::Release);
        if is_on { Ok(()) } else { self.clear() }
    }

    fn clear(&self) -> io::Result<()> {
        let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
        *open = None;
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// In bytes, on the disk.
    fn size(&self) -> u64 {
        fs::metadata(&self.path).map_or(0, |file| file.len())
    }

    fn make(&self) -> Result<Database, redb::Error> {
        let mut builder = Builder::new();
        builder.set_cache_size(MEMORY);
        match builder.create(&self.path) {
            // It's only a copy: one that can't be read is made again.
            Err(DatabaseError::Storage(_) | DatabaseError::UpgradeRequired(_)) => {
                fs::remove_file(&self.path)?;
                Ok(builder.create(&self.path)?)
            }
            made => Ok(made?),
        }
    }

    /// None if it's turned off.
    fn with<T>(&self, work: impl FnOnce(&Database) -> Result<T, redb::Error>) -> Result<Option<T>> {
        loop {
            {
                let open = self.open.read().unwrap_or_else(PoisonError::into_inner);
                if !self.is_on() {
                    return Ok(None);
                }
                if let Some(database) = &*open {
                    return Ok(Some(work(database)?));
                }
            }
            let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
            if open.is_none() && self.is_on() {
                *open = Some(self.make()?);
            }
        }
    }

    /// All or nothing.
    fn write(&self, work: impl FnOnce(&WriteTransaction) -> Result<(), redb::Error>) -> Result<()> {
        let written = self.with(|database| {
            let writing = database.begin_write()?;
            work(&writing)?;
            Ok(writing.commit()?)
        });
        written.map(|_| ())
    }

    /// None if there's nothing yet.
    fn read<T>(
        &self,
        work: impl FnOnce(&ReadTransaction) -> Result<T, redb::Error>,
    ) -> Result<Option<T>> {
        // Looking doesn't make a file.
        if self.open.read().unwrap_or_else(PoisonError::into_inner).is_none() && !self.path.exists()
        {
            return Ok(None);
        }
        let read = self.with(|database| match work(&database.begin_read()?) {
            Err(redb::Error::TableDoesNotExist(_)) => Ok(None),
            read => read.map(Some),
        });
        Ok(read?.flatten())
    }
}
