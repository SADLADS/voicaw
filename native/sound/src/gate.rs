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
