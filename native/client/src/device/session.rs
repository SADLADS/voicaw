//! Who's logged in on this device.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Device, Trouble, files};
use crate::account::{Account, Session};
use crate::encryption::Backup;
use crate::server::{Login, Place};

const PURPOSE: &str = "voicaw/device-session/v1";

/// Somebody's login and keys, and the server they're of.
#[derive(Clone)]
pub struct Kept {
    pub place: Place,
    pub session: Session,
}

/// As it's in the file.
#[derive(Deserialize, Serialize)]
struct Written {
    api: String,
    socket: String,
    token: Zeroizing<String>,
    keys: Zeroizing<String>,
    account: Account,
}

impl Device {
    /// Nobody, if there's no login, or none that this device can open any more.
    pub fn session(&self) -> Result<Option<Kept>, Trouble> {
        let Some(sealed) = files::read(&self.folder.join("session"))? else { return Ok(None) };
        let Ok(opened) = self.key.open(PURPOSE, sealed).map(Zeroizing::new) else {
            return Ok(None);
        };
        let read = || {
            let written: Written = serde_json::from_slice(&opened).ok()?;
            Some(Kept {
                place: Place::new(&written.api, &written.socket)?,
                session: Session {
                    account: written.account,
                    login: Login::read(&written.token)?,
                    keys: Backup::from_json(written.keys).ok()?,
                },
            })
        };
        Ok(read())
    }

    /// To be called again whenever the login's renewed.
    pub fn keep_session(&self, place: &Place, session: &Session) -> Result<(), Trouble> {
        let Session { account, login, keys } = session;
        let written = Written {
            api: place.api().to_string(),
            socket: place.socket().to_string(),
            token: Zeroizing::new(login.token().to_owned()),
            keys: Zeroizing::new(keys.json().to_owned()),
            account: account.clone(),
        };
        // In one piece of memory, so that no part of it stays behind when it grows.
        let mut json = Zeroizing::new(Vec::with_capacity(16 * 1024));
        serde_json::to_writer(&mut *json, &written).map_err(std::io::Error::from)?;
        Ok(files::write(&self.folder.join("session"), &self.key.seal(PURPOSE, &json))?)
    }

    /// Logged out.
    pub fn forget_session(&self) -> Result<(), Trouble> {
        Ok(files::remove(&self.folder.join("session"))?)
    }
}
