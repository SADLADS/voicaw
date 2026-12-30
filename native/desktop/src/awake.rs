//! Keeping the screen on while somebody talks: they touch neither the mouse nor the keyboard then.

use crate::{App, Place};

#[cfg(target_os = "linux")]
#[path = "awake/linux.rs"]
mod kept;
#[cfg(windows)]
#[path = "awake/windows.rs"]
mod kept;

/// The screen doesn't turn itself off, nor the computer go to sleep, until this is dropped. Where the system can't be
/// asked they still do.
pub struct Awake {
    _kept: kept::Kept,
}

impl Awake {
    /// `why`: for the person, where the system says what keeps it awake. Never waits.
    pub fn keep(app: &App, place: &Place, why: String) -> Self {
        Self { _kept: kept::keep(app.name.clone(), place.clone(), why) }
    }
}
