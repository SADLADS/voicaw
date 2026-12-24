//! The desktop's keyring (the Secret Service: GNOME's, KDE's, KeePassXC's...).

use std::path::Path;
use std::time::Duration;

use oo7::dbus::{Collection, Error, Item, Service};
use oo7::zbus::connection::Builder;
use zeroize::Zeroizing;

use super::{Secret, Trouble};
use crate::server::wait_for;

/// How long a keyring can take to keep a key: one that's broken answers nothing for minutes.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });

/// Which one.
pub enum Keyring {
    /// The desktop's.
    Desktop,
    /// Another D-Bus than the desktop's, by its address.
    Bus(String),
    /// None: a file it is.
    None,
}

/// Which of the keyring's secrets is ours. An app with another folder has another.
fn ours(folder: &Path) -> [(&'static str, String); 2] {
    [("application", "voicaw".into()), ("folder", folder.display().to_string())]
}

impl Keyring {
    /// None if there's no keyring. It's never made: that asks the person for a password.
    async fn open(&self) -> Result<Option<Collection>, Error> {
        let service = match self {
            Self::None => return Ok(None),
            Self::Desktop => Service::new().await?,
            Self::Bus(address) => {
                let bus = Builder::address(address.as_str());
                let bus = bus.build().await?;
                Service::new_with_connection(&bus).await?
            }
        };
        service.with_alias(Service::DEFAULT_COLLECTION).await
    }

    /// None if it isn't there any more.
    pub(super) fn get(&self, folder: &Path, _: &str) -> Result<Option<Secret>, Trouble> {
        let get = async {
            let Some(keyring) = self.open().await? else { return Ok(None) };
            if keyring.is_locked().await? {
                keyring.unlock(None).await?;
            }
            let items = keyring.search_items(&ours(folder)).await?;
            let Some(item) = items.first() else { return Ok(None) };
            secret(item).await
        };
        // Not taken for lost: the keyring may only be starting, or the person not wanting to open it now.
        wait_for(get).map_err(|_: Error| Trouble::KeyringLocked)
    }

    /// Has it keep the key. None if it can't, or not without asking the person.
    pub(super) fn hold(&self, folder: &Path, key: &Secret) -> Option<String> {
        let hold = async {
            let Some(keyring) = self.open().await? else { return Ok(false) };
            if keyring.is_locked().await? {
                return Ok(false);
            }
            let ours = ours(folder);
            let bytes = Zeroizing::new(key.to_vec());
            keyring.create_item("Voicaw", &ours, bytes.as_slice(), true, None).await?;
            // Some only say they've kept it.
            let items = keyring.search_items(&ours).await?;
            let Some(item) = items.first() else { return Ok(false) };
            Ok(secret(item).await?.as_ref() == Some(key))
        };
        let is_held = wait_for(async { tokio::time::timeout(PATIENCE, hold).await });
        let is_held = matches!(is_held, Ok::<Result<_, Error>, _>(Ok(true)));
        is_held.then(String::new)
    }
}

async fn secret(item: &Item) -> Result<Option<Secret>, Error> {
    Ok(item.secret().await?.as_bytes().try_into().ok().map(Zeroizing::new))
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
