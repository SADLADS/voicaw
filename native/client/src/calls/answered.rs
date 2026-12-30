//! Which calls were answered on this device. A call's key belongs to its id, and nothing but this makes an id good for
//! one call only: a server that rang again with a call it had recorded could play it back as if somebody were talking
//! now. It's kept when somebody logs out, as whose keys are whose is.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::account::Session;
use crate::device::{Device, Trouble};
use crate::server::Place;

const PURPOSE: &str = "voicaw/device-answered-calls/v1";
const MOST: usize = 300;

pub(super) struct Answered {
    device: Arc<Device>,
    file: String,
    /// The last one is the last.
    calls: Mutex<Vec<String>>,
}

impl Answered {
    /// Waits for the disk.
    pub fn open(device: &Arc<Device>, place: &Place, session: &Session) -> Result<Self, Trouble> {
        let file = device.file_of("answered", place, session.account.id);
        let calls = Mutex::new(device.kept(&file, PURPOSE)?.unwrap_or_default());
        Ok(Self { device: device.clone(), file, calls })
    }

    fn calls(&self) -> MutexGuard<'_, Vec<String>> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn has(&self, call: &str) -> bool {
        self.calls().iter().any(|id| id == call)
    }

    /// Waits for the disk. If that has no room, it's still known until the app's closed.
    pub fn add(&self, call: &str) -> Result<(), Trouble> {
        let mut calls = self.calls();
        calls.push(call.to_owned());
        let over = calls.len().saturating_sub(MOST);
        calls.drain(..over);
        self.device.keep(&self.file, PURPOSE, &*calls)
    }
}
