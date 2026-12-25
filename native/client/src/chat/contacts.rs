//! What this device knows of other people's keys. The server hands them out, so it could give its own and read
//! along: the first identity key there is of somebody is remembered, and another one is only used once it's been
//! accepted (`client/src/services/contactKeys.js`). It's kept when somebody logs out: it's what warns them later.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::{Person, Result, Trouble};
use crate::device::Device;
use crate::encryption::{PublicKeys, safety_number, verify_encryption_key};
use crate::server::Place;

const PURPOSE: &str = "voicaw/device-contacts/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// Their encryption key isn't signed by their identity key: never used.
    Broken,
    /// It's another identity than before: not used until it's accepted.
    Changed,
    /// The one that was there before, or the first.
    Trusted,
    /// And they've compared their safety number.
    Verified,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
struct Pin {
    identity: String,
    encryption: String,
    is_verified: bool,
}

pub struct Contacts {
    device: Arc<Device>,
    file: String,
    pins: Mutex<BTreeMap<i64, Pin>>,
}

impl Contacts {
    pub(super) fn open(device: &Arc<Device>, place: &Place, me: i64) -> Result<Self> {
        let file = device.file_of("contacts", place, me);
        let pins = Mutex::new(device.kept(&file, PURPOSE)?.unwrap_or_default());
        Ok(Self { device: device.clone(), file, pins })
    }

    /// Changes what's known, and waits until it's kept: what isn't can't warn later.
    fn change<T>(&self, change: impl FnOnce(&mut BTreeMap<i64, Pin>) -> T) -> Result<T> {
        let mut pins = self.pins.lock().unwrap_or_else(PoisonError::into_inner);
        let mut changed = pins.clone();
        let answer = change(&mut changed);
        if changed != *pins {
            self.device.keep(&self.file, PURPOSE, &changed)?;
            *pins = changed;
        }
        Ok(answer)
    }

    /// Of several at once. Waits for the disk if there's anybody new.
    pub fn check<'a>(&self, people: impl IntoIterator<Item = &'a Person>) -> Result<Vec<Trust>> {
        let check = |pins: &mut BTreeMap<i64, Pin>, person: &Person| {
            let Some(keys) = person.keys().filter(verify_encryption_key) else {
                return Trust::Broken;
            };
            let PublicKeys { identity, encryption, .. } = keys;
            let pin = pins.entry(person.id).or_insert_with(|| Pin {
                identity: identity.clone(),
                encryption: encryption.clone(),
                is_verified: false,
            });
            if pin.identity != identity {
                return Trust::Changed;
            }
            // Another encryption key's all right: the same identity signed it.
            pin.encryption = encryption;
            if pin.is_verified { Trust::Verified } else { Trust::Trusted }
        };
        self.change(|pins| people.into_iter().map(|person| check(pins, person)).collect())
    }

    /// The key to write to them with, if there's one that can be used.
    pub(super) fn key_of(&self, person: &Person) -> Result<(Trust, Option<String>)> {
        let trust = self.check([person])?[0];
        let is_usable = matches!(trust, Trust::Trusted | Trust::Verified);
        Ok((trust, person.encryption_key.clone().filter(|_| is_usable)))
    }

    /// Their new keys are used from now on, though nobody's compared them.
    pub fn accept(&self, person: &Person) -> Result<()> {
        let keys = person.keys().filter(verify_encryption_key);
        let PublicKeys { identity, encryption, .. } = keys.ok_or(Trouble::Refused)?;
        self.change(|pins| {
            pins.insert(person.id, Pin { identity, encryption, is_verified: false });
        })
    }

    /// The safety number was compared, or that's taken back.
    pub fn set_verified(&self, person: i64, is_verified: bool) -> Result<()> {
        let known =
            self.change(|pins| pins.get_mut(&person).map(|pin| pin.is_verified = is_verified))?;
        known.ok_or(Trouble::Refused)
    }

    /// What two people compare, by the key that's remembered.
    pub fn safety_number(&self, mine: (i64, &str), person: i64) -> Result<String> {
        let pins = self.pins.lock().unwrap_or_else(PoisonError::into_inner);
        let pin = pins.get(&person).ok_or(Trouble::Refused)?;
        Ok(safety_number(mine, (person, &pin.identity))?)
    }
}
