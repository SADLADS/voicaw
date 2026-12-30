//! What happens to the microphone before it's sent: echo cancelling and automatic gain (WebRTC's, as
//! in browsers), the input volume, noise suppression, the gate, then push to talk.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use sonora::config::{
    AdaptiveDigital, EchoCanceller, GainController2, MaxProcessingRate, NoiseSuppression,
    NoiseSuppressionLevel, Pipeline,
};
use sonora::{AudioProcessing, Config, StreamConfig};

use crate::gate::Gate;
use crate::noise::{DeepFilter, LoadedDeepFilter, Rnnoise};
use crate::{FRAME, Frame, Opens, RATE, loudness};

/// Which noise suppression. Only ever one: two in a row make a voice sound worse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noise {
    /// RNNoise.
    Standard,
    /// DeepFilterNet.
    Strong,
    /// WebRTC's, what "Browser" is today.
    WebRtc,
    Off,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub echo_cancelling: bool,
    pub automatic_gain: bool,
    pub noise: Noise,
    /// 0 to 2.
    pub volume: f32,
    pub gate: Opens,
    /// Nothing's sent: push to talk, while its key isn't held. Not the same as being muted: the microphone stays on,
    /// so the first word isn't lost.
    pub is_held_back: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            echo_cancelling: true,
            automatic_gain: true,
            noise: Noise::Standard,
            volume: 1.,
            gate: Opens::ForSpeech,
            is_held_back: false,
        }
    }
}

/// What the gate made of a frame, for the meter in Settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub db: f64,
    pub open: bool,
}

/// Set once this computer couldn't keep up with DeepFilterNet; RNNoise is used until the app restarts.
static TOO_SLOW: AtomicBool = AtomicBool::new(false);

/// Whether Strong turned out too much for this computer, so Standard is used instead (Settings says so).
pub fn strong_is_too_slow() -> bool {
    TOO_SLOW.load(Ordering::Relaxed)
}

pub struct Chain {
    settings: Settings,
    webrtc: Option<AudioProcessing>,
    strong: Strong,
    rnnoise: Rnnoise,
    gate: Gate,
    /// How much of it push to talk lets through.
    sent: f32,
}

/// How much more and less of it each sample: 5 ms to all of it, 15 to nothing, so it doesn't click.
const LET_THROUGH: f32 = 1. / (0.005 * RATE as f32);
const HELD_BACK: f32 = 1. / (0.015 * RATE as f32);

impl Chain {
    pub fn new(settings: Settings) -> Self {
        let (webrtc, strong) = (webrtc(&settings), Strong::wanted(&settings));
        let sent = if settings.is_held_back { 0. } else { 1. };
        Self { settings, webrtc, strong, rnnoise: Rnnoise::new(), gate: Gate::new(), sent }
    }

    /// Other settings, without a gap in the sound.
    pub fn set(&mut self, settings: Settings) {
        let before = std::mem::replace(&mut self.settings, settings);
        let of_webrtc =
            |of: &Settings| (of.echo_cancelling, of.automatic_gain, of.noise == Noise::WebRtc);
        if of_webrtc(&before) != of_webrtc(&self.settings) {
            self.webrtc = webrtc(&self.settings);
        }
        if before.noise != self.settings.noise {
            self.strong = Strong::wanted(&self.settings);
        }
    }

    #[cfg(test)]
    pub(crate) fn is_loading(&mut self) -> bool {
        self.strong.is_loading()
    }

    /// What the speakers are playing, before the microphone can hear it: what echo cancelling takes out.
    pub fn playing(&mut self, frame: &Frame) {
        if let Some(webrtc) = self.webrtc.as_mut().filter(|_| self.settings.echo_cancelling) {
            let mut unused = [0.; FRAME];
            // Fails only for a frame of the wrong size.
            let _ = webrtc.process_render_f32(&[frame], &mut [&mut unused]);
        }
    }

    /// Turns a frame from the microphone into the next one to send.
    pub fn process(&mut self, frame: &mut Frame) -> Level {
        if let Some(webrtc) = &mut self.webrtc {
            let mut output = [0.; FRAME];
            if webrtc.process_capture_f32(&[&*frame], &mut [&mut output]).is_ok() {
                *frame = output;
            }
        }
        if self.settings.volume != 1. {
            frame.iter_mut().for_each(|sample| *sample *= self.settings.volume);
        }
        let strong = self.strong.process(frame);
        let standard = self.settings.noise == Noise::Standard
            || (self.settings.noise == Noise::Strong && !strong);
        let mut speech = 0.;
        if standard || self.settings.gate == Opens::ForSpeech {
            let (quieter, likely) = self.rnnoise.process(frame);
            speech = likely;
            if standard {
                *frame = quieter;
            }
        }
        let db = loudness(frame);
        self.gate.process(frame, self.settings.gate, speech, db);
        self.hold_back(frame);
        Level { db, open: self.gate.is_open() }
    }

    fn hold_back(&mut self, frame: &mut Frame) {
        let step = if self.settings.is_held_back { -HELD_BACK } else { LET_THROUGH };
        for sample in frame {
            self.sent = (self.sent + step).clamp(0., 1.);
            *sample *= self.sent;
        }
    }
}

/// WebRTC's own processing, set as Chrome sets it. One difference: automatic gain never moves the
/// system's microphone volume, only what's sent.
fn webrtc(settings: &Settings) -> Option<AudioProcessing> {
    let noise = settings.noise == Noise::WebRtc;
    if !(settings.echo_cancelling || settings.automatic_gain || noise) {
        return None;
    }
    let config = Config {
        pipeline: Pipeline {
            maximum_internal_processing_rate: MaxProcessingRate::Rate48kHz,
            ..Default::default()
        },
        echo_canceller: settings.echo_cancelling.then(EchoCanceller::default),
        noise_suppression: noise
            .then(|| NoiseSuppression { level: NoiseSuppressionLevel::High, ..Default::default() }),
        gain_controller2: settings.automatic_gain.then(|| GainController2 {
            adaptive_digital: Some(AdaptiveDigital::default()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mono = StreamConfig::new(RATE, 1);
    Some(AudioProcessing::builder().config(config).capture_config(mono).render_config(mono).build())
}

/// Too slow: frames taking over 80% of their own length on average, for three seconds running. (A
/// busy moment now and then doesn't count.)
const WINDOW: u32 = 100;
const MOST: Duration = Duration::from_millis(800);
const SLOW_WINDOWS: u32 = 3;

/// DeepFilterNet, which loads while the microphone's already on (RNNoise until then).
enum Strong {
    Off,
    Loading(Receiver<LoadedDeepFilter>),
    On { filter: Box<DeepFilter>, pace: Pace },
}

#[derive(Default)]
struct Pace {
    frames: u32,
    spent: Duration,
    slow: u32,
}

impl Pace {
    /// Whether it's been too slow for too long.
    fn took(&mut self, time: Duration) -> bool {
        self.spent += time;
        self.frames += 1;
        if self.frames == WINDOW {
            self.slow = if self.spent > MOST { self.slow + 1 } else { 0 };
            (self.frames, self.spent) = (0, Duration::ZERO);
        }
        self.slow >= SLOW_WINDOWS
    }
}

impl Strong {
    fn wanted(settings: &Settings) -> Self {
        if settings.noise != Noise::Strong || strong_is_too_slow() {
            return Self::Off;
        }
        let (loaded, loading) = channel();
        let started = thread::Builder::new().name("deepfilter".into()).spawn(move || {
            if let Ok(filter) = LoadedDeepFilter::load() {
                // Nobody's waiting any more if it was turned off meanwhile.
                let _ = loaded.send(filter);
            }
        });
        if started.is_ok() { Self::Loading(loading) } else { Self::Off }
    }

    /// Whether it's still loading.
    fn is_loading(&mut self) -> bool {
        let Self::Loading(loading) = self else { return false };
        match loading.try_recv() {
            Ok(loaded) => {
                *self = loaded.start().map_or(Self::Off, |filter| Self::On {
                    filter: Box::new(filter),
                    pace: Pace::default(),
                });
            }
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => *self = Self::Off,
        }
        false
    }

    /// Takes the noise out of the frame, if it's there to do it.
    fn process(&mut self, frame: &mut Frame) -> bool {
        if self.is_loading() {
            return false;
        }
        let Self::On { filter, pace } = self else { return false };
        let started = Instant::now();
        if filter.process(frame).is_err() {
            *self = Self::Off;
            return false;
        }
        if pace.took(started.elapsed()) {
            TOO_SLOW.store(true, Ordering::Relaxed);
            *self = Self::Off;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_means_three_seconds_running() {
        let (slow, quick) = (Duration::from_millis(9), Duration::from_millis(1));
        let mut pace = Pace::default();
        let mut second = |time| (0..WINDOW).any(|_| pace.took(time));
        assert!(!second(slow) && !second(slow) && !second(quick), "a quick second starts it again");
        assert!(!second(slow) && !second(slow) && second(slow));
    }
}
