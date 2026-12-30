//! Something small that an account keeps on this device, sealed, and forgets when it's logged out.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Device, Trouble};
use crate::account::Session;
use crate::server::Place;

pub(crate) struct Small<T> {
    device: Arc<Device>,
    file: String,
    purpose: &'static str,
    now: Mutex<T>,
    /// What's on the disk. None once they've logged out: nothing's kept after that.
    kept: Mutex<Option<T>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Clone + Default + DeserializeOwned + PartialEq + Serialize> Small<T> {
    /// Waits for the disk. What can't be read is as if there were nothing.
    pub(crate) fn open(
        device: &Arc<Device>,
        (name, purpose): (&str, &'static str),
        place: &Place,
        session: &Session,
    ) -> Self {
        let file = device.file_of(name, place, session.account.id);
        let kept: T = device.kept(&file, purpose).ok().flatten().unwrap_or_default();
        let (now, kept) = (Mutex::new(kept.clone()), Mutex::new(Some(kept)));
        Self { device: device.clone(), file, purpose, now, kept }
    }

    /// As it is now. It may be changed: to be kept by [`Self::keep`].
    pub(crate) fn now(&self) -> MutexGuard<'_, T> {
        locked(&self.now)
    }

    /// Waits for the disk. Whichever of several is the last to come here, it's how it is by then that's kept.
    pub(crate) fn keep(&self) -> Result<(), Trouble> {
        let mut kept = locked(&self.kept);
        let now = self.now().clone();
        if kept.as_ref().is_some_and(|kept| *kept != now) {
            self.device.keep(&self.file, self.purpose, &now)?;
            *kept = Some(now);
        }
        Ok(())
    }

    /// They've logged out. Waits for the disk.
    pub(crate) fn end(&self) -> Result<(), Trouble> {
        *locked(&self.kept) = None;
        self.device.forget(&self.file)
    }
}
