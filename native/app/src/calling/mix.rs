//! Everybody's voices, played together.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use rtrb::{Consumer, Producer, RingBuffer};
use voicaw_sound::FRAME;

/// Left and right.
type Sample = [f32; 2];

/// What waits before a voice begins, beside what's played just then: it comes every 10 ms, but not to the moment.
const AHEAD: usize = 2 * FRAME;
/// More than this waiting isn't caught up with bit by bit any more: the computer was held up.
const LATE: usize = 10 * FRAME;
/// Room for what comes while the speakers don't play.
const ROOM: usize = 50 * FRAME;

#[derive(Default)]
pub(super) struct Mix {
    voices: Mutex<Vec<Voice>>,
    /// An `f32`'s bits.
    loudness: AtomicU32,
}

/// Where one voice comes in, until it's dropped.
pub(super) struct Comes(Producer<Sample>);

struct Voice {
    waiting: Consumer<Sample>,
    is_playing: bool,
}

impl Comes {
    /// The next of it, left and right by turns.
    pub(super) fn play(&mut self, sound: &[i16]) {
        let samples = sound.as_chunks::<2>().0;
        // Full if nobody plays it, without speakers: what's new is lost, and what's old left out when they're back.
        let room = self.0.slots().min(samples.len());
        if let Ok(chunk) = self.0.write_chunk_uninit(room) {
            chunk.fill_from_iter(samples.iter().map(|it| it.map(|it| f32::from(it) / 32768.)));
        }
    }
}

impl Mix {
    pub(super) fn add(&self) -> Comes {
        let (comes, waiting) = RingBuffer::new(ROOM);
        let mut voices = self.voices.lock().unwrap_or_else(PoisonError::into_inner);
        voices.retain(|voice| !voice.waiting.is_abandoned());
        voices.push(Voice { waiting, is_playing: false });
        Comes(comes)
    }

    /// 1 is as they come.
    pub(super) fn set_loudness(&self, loudness: f32) {
        self.loudness.store(loudness.to_bits(), Ordering::Relaxed);
    }

    /// Puts what's next of everybody into `out`. `was`: how loud the last of it was, so a change doesn't click. Never
    /// waits for long: the lock is otherwise only held to add a voice.
    pub(super) fn fill(&self, out: &mut [Sample], was: &mut f32) {
        out.fill([0.; 2]);
        let mut voices = self.voices.lock().unwrap_or_else(PoisonError::into_inner);
        voices.iter_mut().for_each(|voice| voice.add_to(out));
        drop(voices);
        let loudness = f32::from_bits(self.loudness.load(Ordering::Relaxed));
        let step = (loudness - *was) / out.len().max(1) as f32;
        for sample in out {
            *was += step;
            *sample = sample.map(|it| (it * *was).clamp(-1., 1.));
        }
        *was = loudness;
    }
}

impl Voice {
    fn add_to(&mut self, out: &mut [Sample]) {
        let (wanted, waiting) = (out.len(), self.waiting.slots());
        self.is_playing &= waiting > wanted;
        self.is_playing |= waiting >= wanted + AHEAD;
        if !self.is_playing || wanted < 2 {
            return;
        }
        if waiting > wanted + LATE
            && let Ok(late) = self.waiting.read_chunk(waiting - wanted - AHEAD)
        {
            late.commit_all();
        }
        // The speakers don't count time quite as whoever sends it does. One sample more or less isn't heard.
        let taken = match self.waiting.slots() - wanted {
            left if left > AHEAD + FRAME => wanted + 1,
            left if left < AHEAD - FRAME => wanted - 1,
            _ => wanted,
        };
        let Ok(chunk) = self.waiting.read_chunk(taken) else { return };
        let (first, second) = chunk.as_slices();
        let sample = |at: usize| first.get(at).or_else(|| second.get(at - first.len()));
        let step = (taken - 1) as f64 / (wanted - 1) as f64;
        for (at, out) in out.iter_mut().enumerate() {
            let at = at as f64 * step;
            let (before, part) = (at as usize, at.fract() as f32);
            let Some(from) = sample(before) else { break };
            let to = sample(before + 1).unwrap_or(from);
            for side in 0..2 {
                out[side] += from[side] + (to[side] - from[side]) * part;
            }
        }
        chunk.commit_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUARTER: [i16; 2 * FRAME] = [8192; 2 * FRAME];

    fn mix() -> (Mix, impl Fn(&Mix) -> [Sample; FRAME]) {
        let mix = Mix::default();
        mix.set_loudness(1.);
        let next = |mix: &Mix| {
            let mut out = [[9.; 2]; FRAME];
            mix.fill(&mut out, &mut f32::from_bits(mix.loudness.load(Ordering::Relaxed)));
            out
        };
        (mix, next)
    }

    #[test]
    fn voices_are_heard_together_once_there_is_enough() {
        let (mix, next) = mix();
        assert_eq!(next(&mix), [[0.; 2]; FRAME]);
        let (mut one, mut other) = (mix.add(), mix.add());
        (0..2).for_each(|_| one.play(&QUARTER));
        assert_eq!(next(&mix), [[0.; 2]; FRAME]);
        (0..2).for_each(|_| one.play(&QUARTER));
        assert_eq!(next(&mix), [[0.25; 2]; FRAME]);
        (0..4).for_each(|_| other.play(&QUARTER));
        assert_eq!(next(&mix), [[0.5; 2]; FRAME]);
        // They leave: what they said last is still heard.
        drop(one);
        assert_eq!(next(&mix), [[0.5; 2]; FRAME]);
        // Loud ones together aren't louder than there is.
        mix.set_loudness(4.);
        other.play(&QUARTER);
        assert_eq!(next(&mix), [[1.; 2]; FRAME]);
        mix.set_loudness(0.);
        other.play(&QUARTER);
        assert_eq!(next(&mix), [[0.; 2]; FRAME]);
    }

    #[test]
    fn a_change_of_loudness_doesnt_click() {
        let (mix, _) = mix();
        let mut voice = mix.add();
        (0..4).for_each(|_| voice.play(&QUARTER));
        let (mut out, mut was) = ([[0.; 2]; FRAME], 0.);
        mix.fill(&mut out, &mut was);
        assert!(out.is_sorted_by(|a, b| a[0] < b[0]) && out[0][0] < 0.001, "{:?}", out[0]);
        assert_eq!(was, 1.);
    }

    /// Whether the one or the other counts faster, nothing's missing and it doesn't come later and later.
    #[test]
    fn speakers_that_count_otherwise_are_followed() {
        for sent in [FRAME - 1, FRAME + 1] {
            let (mix, next) = mix();
            let mut voice = mix.add();
            let mut at = 0_f32;
            let mut comes = || {
                let sound: Vec<i16> = (0..sent)
                    .flat_map(|_| {
                        at += 1.;
                        [((at * 0.02).sin() * 8192.) as i16; 2]
                    })
                    .collect();
                voice.play(&sound);
            };
            (0..4).for_each(|_| comes());
            let mut last = None;
            for _ in 0..2000 {
                comes();
                for sample in next(&mix) {
                    let now = sample[0];
                    let step = last.replace(now).map_or(0., |last: f32| (now - last).abs());
                    // The wave itself never steps by more than 0.005.
                    assert!(step < 0.006, "{sent}: a step of {step}");
                }
            }
            let waiting = mix.voices.lock().unwrap()[0].waiting.slots();
            assert!((FRAME / 2..5 * FRAME).contains(&waiting), "{sent}: {waiting}");
        }
    }

    #[test]
    fn what_waited_too_long_is_left_out() {
        let (mix, next) = mix();
        let mut voice = mix.add();
        (0..40).for_each(|_| voice.play(&QUARTER));
        next(&mix);
        let waiting = mix.voices.lock().unwrap()[0].waiting.slots();
        assert_eq!(waiting, AHEAD);
    }
}
