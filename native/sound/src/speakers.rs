//! What's played, and what echo cancelling is told of it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::devices::Play;
use crate::{Error, FRAME, Frame, RATE, Sound, locked};

/// What the speakers are playing, for the microphone to take out of what it hears. One for the app: a call and a video
/// play side by side, and the microphone hears both.
#[derive(Clone, Default)]
pub struct Playing(Arc<Mutex<Vec<Consumer<f32>>>>);

/// Half a second: only full while no microphone's on.
const KEPT: usize = RATE as usize / 2;
/// One that has this much waiting isn't held up by another that has nothing: that one is just ending.
const NO_LONGER_WAITS: usize = 3 * FRAME;

impl Playing {
    /// For something else that plays, until it's dropped.
    fn add(&self) -> Producer<f32> {
        let (played, heard) = RingBuffer::new(KEPT);
        let mut all = locked(&self.0);
        // What stopped while no microphone was on.
        all.retain(|ring| !ring.is_abandoned());
        all.push(heard);
        played
    }

    /// The next frame of it all, once everything that plays has played its part.
    pub(crate) fn next(&self) -> Option<Frame> {
        // The speakers never wait for this: it's only held here, and when something starts to play.
        let mut all = locked(&self.0);
        all.retain(|ring| !ring.is_abandoned() || ring.slots() >= FRAME);
        let has = |ring: &Consumer<f32>, samples| ring.slots() >= samples;
        let is_there = !all.is_empty() && all.iter().all(|ring| has(ring, FRAME));
        if !is_there && !all.iter().any(|ring| has(ring, NO_LONGER_WAITS)) {
            return None;
        }
        let mut frame = [0.; FRAME];
        for ring in &mut *all {
            if let Ok(chunk) = ring.read_chunk(FRAME) {
                frame.iter_mut().zip(chunk).for_each(|(sample, played)| *sample += played);
            }
        }
        Some(frame)
    }

    /// Forgets what was played before the microphone was on.
    pub(crate) fn forget(&self) {
        while self.next().is_some() {}
    }
}

fn played(ring: &mut Producer<f32>, samples: &[[f32; 2]]) {
    let room = ring.slots().min(samples.len());
    if let Ok(chunk) = ring.write_chunk_uninit(room) {
        chunk.fill_from_iter(samples.iter().map(|[left, right]| (left + right) / 2.));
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
        let mut ring = playing.add();
        let play: Play = Box::new(move |samples, delay| {
            fill(samples, delay);
            played(&mut ring, samples);
        });
        Ok(Self { _stream: sound.host()?.play(device, play)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_plays_side_by_side_is_heard_together() {
        let playing = Playing::default();
        assert!(playing.next().is_none());
        let (mut call, mut video) = (playing.add(), playing.add());
        let (quiet, loud) = ([[0.25; 2]; FRAME], [[0.5; 2]; FRAME]);
        played(&mut call, &quiet);
        assert!(playing.next().is_none(), "the video's part is still to come");
        played(&mut video, &loud);
        assert_eq!(playing.next(), Some([0.75; FRAME]));
        assert!(playing.next().is_none());
        // It isn't waited for once it's stopped for good, nor while it says nothing.
        (0..3).for_each(|_| played(&mut call, &quiet));
        assert_eq!(playing.next(), Some([0.25; FRAME]));
        assert!(playing.next().is_none());
        drop(video);
        assert_eq!(playing.next(), Some([0.25; FRAME]));
        assert_eq!(playing.next(), Some([0.25; FRAME]));
        assert!(playing.next().is_none());
    }
}
