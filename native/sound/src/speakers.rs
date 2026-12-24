//! What's played, and what echo cancelling is told of it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::devices::Play;
use crate::{Error, FRAME, Frame, RATE, Sound, locked};

/// What the speakers are playing, for the microphone to take out of what it hears. One for the app.
#[derive(Clone)]
pub struct Playing(Arc<Ring>);

/// Each end is used by one thread at a time, so nothing ever waits for these locks.
struct Ring {
    played: Mutex<Producer<f32>>,
    heard: Mutex<Consumer<f32>>,
}

impl Default for Playing {
    fn default() -> Self {
        // Half a second: only full while no microphone's on.
        let (played, heard) = RingBuffer::new(RATE as usize / 2);
        Self(Arc::new(Ring { played: Mutex::new(played), heard: Mutex::new(heard) }))
    }
}

impl Playing {
    fn played(&self, samples: &[[f32; 2]]) {
        let mut ring = locked(&self.0.played);
        let room = ring.slots().min(samples.len());
        if let Ok(chunk) = ring.write_chunk_uninit(room) {
            chunk.fill_from_iter(samples.iter().map(|[left, right]| (left + right) / 2.));
        }
    }

    /// The next frame, if all of it's been played.
    pub(crate) fn next(&self) -> Option<Frame> {
        let mut ring = locked(&self.0.heard);
        let mut frame = [0.; FRAME];
        let chunk = ring.read_chunk(FRAME).ok()?;
        frame.iter_mut().zip(chunk).for_each(|(sample, played)| *sample = played);
        Some(frame)
    }

    /// Forgets what was played before the microphone was on.
    pub(crate) fn forget(&self) {
        while self.next().is_some() {}
    }
}

/// The speakers, playing until this is dropped.
pub struct Speakers {
    _stream: crate::devices::Stream,
}

impl Speakers {
    /// `fill` is given silence to put the next sound in (left and right, 48,000 a second), and about how long
    /// from now that's heard: some 30 ms, much more with Bluetooth. It's called on
    /// a thread that mustn't wait: no locks others hold for long, no files. It's dropped if the speakers
    /// stop, by being unplugged or by an error: open them again, on another device if there is one.
    pub fn open(
        sound: &Sound,
        device: Option<&str>,
        playing: &Playing,
        mut fill: impl FnMut(&mut [[f32; 2]], Duration) + Send + 'static,
    ) -> Result<Self, Error> {
        let playing = playing.clone();
        let play: Play = Box::new(move |samples, delay| {
            fill(samples, delay);
            playing.played(samples);
        });
        Ok(Self { _stream: sound.host()?.play(device, play)? })
    }
}
