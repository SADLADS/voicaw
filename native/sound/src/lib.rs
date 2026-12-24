//! Sound for calls and the microphone test: what `client/src/voice`'s noise suppression, gate and
//! settings do today in the browser. All of it on this device; nothing here sends anything.
//!
//! Everything is mono, 48,000 samples a second, in frames of 10 ms: what the noise suppression, the
//! echo canceller and calls all work in.

mod chain;
mod devices;
mod gate;
mod microphone;
mod noise;
#[cfg(target_os = "linux")]
mod pulse;
mod speakers;
mod system;
#[cfg(test)]
mod tests;

pub use chain::{Chain, Level, Noise, Settings, strong_is_too_slow};
pub use devices::{Device, Devices, Error, Sound};
pub use gate::{ALWAYS_OPEN_DB, Opens};
pub use microphone::{Heard, Microphone};
pub use speakers::{Playing, Speakers};

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Samples a second.
pub const RATE: u32 = 48_000;
/// Samples in a frame.
pub const FRAME: usize = RATE as usize / 100;

/// 10 ms of sound.
pub type Frame = [f32; FRAME];

/// How loud a frame is, in dB below the loudest there can be (-100: silence).
pub fn loudness(frame: &Frame) -> f64 {
    let sum: f64 = frame.iter().map(|&sample| f64::from(sample).powi(2)).sum();
    (10. * (sum / FRAME as f64).log10()).max(-100.)
}

/// Nothing here leaves something half done if it panics while it holds a lock.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
