//! The microphones and speakers there are, and streams to and from them. On Linux that's PulseAudio or
//! PipeWire, spoken to directly; on a Linux without either ALSA, through
//! `cpal`; on Windows WASAPI.

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::locked;
#[cfg(target_os = "linux")]
use crate::pulse::Pulse;
#[cfg(target_os = "linux")]
use crate::system::System;
#[cfg(windows)]
use crate::wasapi::Wasapi;

/// A microphone or speakers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Stays the same when it's unplugged and plugged in again.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub microphones: Vec<Device>,
    pub speakers: Vec<Device>,
    /// The names of the ones the system uses when none is chosen.
    pub default_microphone: Option<String>,
    pub default_speakers: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    /// There's no microphone (or no speakers) at all.
    NoDevice,
    /// The system doesn't let us.
    NotAllowed,
    /// Another program has it to itself.
    Busy,
    Other(anyhow::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDevice => f.write_str("no device"),
            Self::NotAllowed => f.write_str("not allowed"),
            Self::Busy => f.write_str("device busy"),
            Self::Other(error) => write!(f, "{error:#}"),
        }
    }
}

impl std::error::Error for Error {}

/// Takes what a microphone hears, in pieces of any length. Dropped when the stream ends.
pub(crate) type Hear = Box<dyn FnMut(&[f32]) + Send>;
/// Fills what the speakers play next (left and right), given how long from now it's heard. Dropped when the
/// stream ends.
pub(crate) type Play = Box<dyn FnMut(&mut [[f32; 2]], Duration) + Send>;
/// A stream, for as long as it's kept.
pub(crate) type Stream = Box<dyn Send>;

/// What a system's sound can do. A device that's gone means the default one, as does none.
pub(crate) trait Host: Send + Sync {
    fn devices(&self) -> Result<Devices, Error>;
    fn hear(&self, device: Option<&str>, hear: Hear) -> Result<Stream, Error>;
    fn play(&self, device: Option<&str>, play: Play) -> Result<Stream, Error>;
    /// Whether it can still be used (a sound server can be restarted).
    fn is_there(&self) -> bool;
}

/// The computer's sound. Everything here waits for the system, so not on the window's thread.
#[derive(Clone, Default)]
pub struct Sound(Arc<Mutex<Option<Arc<dyn Host>>>>);

impl Sound {
    /// Connected to on first use, and again if it went away.
    pub(crate) fn host(&self) -> Result<Arc<dyn Host>, Error> {
        let mut host = locked(&self.0);
        if let Some(host) = host.as_ref().filter(|host| host.is_there()) {
            return Ok(host.clone());
        }
        #[cfg(target_os = "linux")]
        let found: Arc<dyn Host> = match Pulse::connect() {
            Some(pulse) => Arc::new(pulse),
            None => Arc::new(System::new()),
        };
        #[cfg(windows)]
        let found: Arc<dyn Host> = Arc::new(Wasapi::new()?);
        Ok(host.insert(found).clone())
    }

    /// Takes about a millisecond, so while a list of them is on screen it can be asked every second.
    pub fn devices(&self) -> Result<Devices, Error> {
        self.host()?.devices()
    }
}
