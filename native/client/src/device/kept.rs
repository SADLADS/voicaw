//! Small things an account keeps on this device, each in a file of its own.

use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::{Device, Trouble, files};
use crate::encryption::Key;
use crate::server::Place;

impl Device {
    /// The name of an account's file. The server's in it only as a hash.
    pub(crate) fn file_of(&self, name: &str, place: &Place, account: i64) -> String {
        let hash = Sha256::digest(format!("{}|{account}", place.api()));
        format!("{name}-{}", data_encoding::HEXLOWER.encode(&hash[..12]))
    }

    pub(crate) fn path_of(&self, file: &str) -> PathBuf {
        self.folder.join(file)
    }

    /// What everything that's kept on this device is sealed with.
    pub(crate) fn key(&self) -> &Key {
        &self.key
    }

    /// None if there's nothing. One that can't be read is an error, as what's in it can't be found out again.
    pub(crate) fn kept<T: DeserializeOwned>(
        &self,
        file: &str,
        purpose: &str,
    ) -> Result<Option<T>, Trouble> {
        let Some(sealed) = files::read(&self.folder.join(file))? else { return Ok(None) };
        let opened = self.key.open(purpose, sealed).map(Zeroizing::new);
        let opened = opened.map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
        Ok(Some(serde_json::from_slice(&opened).map_err(std::io::Error::from)?))
    }

    pub(crate) fn forget(&self, file: &str) -> Result<(), Trouble> {
        Ok(files::remove(&self.folder.join(file))?)
    }

    pub(crate) fn keep(
        &self,
        file: &str,
        purpose: &str,
        value: &impl Serialize,
    ) -> Result<(), Trouble> {
        let json = Zeroizing::new(serde_json::to_vec(value).map_err(std::io::Error::from)?);
        Ok(files::write(&self.folder.join(file), &self.key.seal(purpose, &json))?)
    }
}
