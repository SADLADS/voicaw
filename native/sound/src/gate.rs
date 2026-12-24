//! The microphone's gate (Settings → Voice & video, Input sensitivity): silence between words, so
//! typing and breathing aren't sent. `client/src/voice/noise/gate.js` says why it's as it is.

use crate::{FRAME, Frame, RATE};

/// A loudness that never closes the gate.
pub const ALWAYS_OPEN_DB: f64 = -100.;

/// Speech (0 to 1, from RNNoise) that opens it, two frames running; and that keeps it open.
const OPEN_SPEECH: f64 = 0.6;
const KEEP_SPEECH: f64 = 0.3;
/// Frames it stays open after the last that opened it: 300 ms.
const HOLD: u32 = 30;
/// How much louder and quieter each sample: opened in 5 ms, closed in 80.
const ATTACK: f64 = 1. / (0.005 * RATE as f64);
const RELEASE: f64 = 1. / (0.08 * RATE as f64);
/// Frames that wait, so it's open from the frame before the first one of speech.
const AHEAD: usize = 2;

/// What opens the gate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opens {
    /// Somebody speaking.
    ForSpeech,
    /// Anything this loud (dB).
    From(f64),
}

pub(crate) struct Gate {
    waiting: [(Frame, bool); AHEAD],
    /// Which of them is the oldest.
    oldest: usize,
    last_speech: f64,
    hold: u32,
    gain: f64,
    open: bool,
}

impl Gate {
    pub(crate) fn new() -> Self {
        Self {
            waiting: [([0.; FRAME], false); AHEAD],
            oldest: 0,
            last_speech: 0.,
            hold: 0,
            gain: 0.,
            open: false,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    fn opened_by(&self, opens: Opens, speech: f64, db: f64) -> bool {
        match opens {
            Opens::From(loudness) => loudness <= ALWAYS_OPEN_DB || db >= loudness,
            Opens::ForSpeech if self.open => speech >= KEEP_SPEECH,
            Opens::ForSpeech => speech >= OPEN_SPEECH && self.last_speech >= OPEN_SPEECH,
        }
    }

    /// Takes this frame, and leaves in its place the one `AHEAD` before it, gated.
    pub(crate) fn process(&mut self, frame: &mut Frame, opens: Opens, speech: f64, db: f64) {
        let now = self.opened_by(opens, speech, db);
        self.last_speech = speech;
        let ahead = now || self.waiting.iter().any(|(_, opens)| *opens);
        self.open = ahead || self.hold > 0;
        self.hold = if ahead { HOLD } else { self.hold.saturating_sub(1) };

        std::mem::swap(frame, &mut self.waiting[self.oldest].0);
        self.waiting[self.oldest].1 = now;
        self.oldest = (self.oldest + 1) % AHEAD;

        for sample in frame {
            self.gain = if self.open {
                (self.gain + ATTACK).min(1.)
            } else {
                (self.gain - RELEASE).max(0.)
            };
            *sample = (f64::from(*sample) * self.gain) as f32;
        }
    }
}

/// Today's app's tests (`client/src/voice/noise/noise.test.js`).
#[cfg(test)]
mod tests {
    use super::*;

    /// How open it was for each frame sent (0 to 1), given how likely each is speech.
    fn opened(gate: &mut Gate, opens: Opens, db: f64, frames: &[f64]) -> Vec<f32> {
        let one = |speech: &f64| {
            let mut frame = [1.; FRAME];
            gate.process(&mut frame, opens, *speech, db);
            frame.iter().sum::<f32>() / FRAME as f32
        };
        frames.iter().map(one).collect()
    }

    fn for_speech(frames: &[f64]) -> Vec<f32> {
        opened(&mut Gate::new(), Opens::ForSpeech, -20., frames)
    }

    #[test]
    fn opens_a_frame_before_speech() {
        let gains = for_speech(&[0., 0., 0., 0.9, 0.9, 0.9, 0.9]);
        assert_eq!(gains[..4], [0.; 4]);
        assert!(gains[4] > 0.5);
        assert_eq!(gains[5], 1.);
    }

    #[test]
    fn one_frame_like_speech_is_a_key_click() {
        let clicks: Vec<_> = (0..60).map(|i| if i % 10 == 5 { 0.95 } else { 0.1 }).collect();
        assert_eq!(for_speech(&clicks), [0.; 60]);
    }

    #[test]
    fn holds_on_after_speech_then_fades() {
        let gains = for_speech(&[&[0.9; 2][..], &[0.; 60]].concat());
        assert_eq!((gains[20], gains[50]), (1., 0.));
    }

    #[test]
    fn weaker_speech_keeps_it_open_but_does_not_open_it() {
        assert_eq!(for_speech(&[0.4; 40]), [0.; 40]);
        assert_eq!(for_speech(&[&[0.9; 2][..], &[0.4; 80]].concat()).last(), Some(&1.));
    }

    #[test]
    fn opens_on_loudness_or_never_shuts() {
        let mut gate = Gate::new();
        assert_eq!(opened(&mut gate, Opens::From(-40.), -60., &[1.; 10]), [0.; 10]);
        assert_eq!(opened(&mut gate, Opens::From(-40.), -30., &[0.; 10]).last(), Some(&1.));
        let always = Opens::From(ALWAYS_OPEN_DB);
        assert_eq!(opened(&mut gate, always, -100., &[0.; 60]).last(), Some(&1.));
    }
}
