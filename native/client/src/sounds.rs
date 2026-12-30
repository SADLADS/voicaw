//! The app's own sounds (`client/src/sounds/soundList.js`, `sounds.js`): what each is made of, and which somebody wants to
//! hear, how loud.

use std::collections::BTreeSet;
use std::f32::consts::TAU;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Samples a second.
pub const RATE: f32 = 48_000.;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Sound {
    Mute,
    Unmute,
    Deafen,
    Undeafen,
    PushToTalkOn,
    PushToTalkOff,
    UserJoin,
    UserLeave,
    Disconnect,
    IncomingRing,
    OutgoingRing,
}

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Triangle,
}

/// How a note comes and goes.
#[derive(Clone, Copy)]
enum Shape {
    /// Struck, and fading.
    Bell,
    /// Held.
    Flat,
}

struct Tone {
    /// When each begins, its pitch, and how long it is.
    notes: &'static [(f32, f32, f32)],
    volume: f32,
    wave: Wave,
    shape: Shape,
}

const fn bell(notes: &'static [(f32, f32, f32)], volume: f32) -> Tone {
    Tone { notes, volume, wave: Wave::Sine, shape: Shape::Bell }
}

const fn soft(notes: &'static [(f32, f32, f32)], volume: f32) -> Tone {
    Tone { notes, volume, wave: Wave::Triangle, shape: Shape::Bell }
}

const fn held(notes: &'static [(f32, f32, f32)], volume: f32) -> Tone {
    Tone { notes, volume, wave: Wave::Sine, shape: Shape::Flat }
}

impl Sound {
    fn tone(self) -> Tone {
        match self {
            Self::Mute => soft(&[(0., 784., 0.09), (0.07, 523.3, 0.16)], 0.06),
            Self::Unmute => soft(&[(0., 523.3, 0.09), (0.07, 784., 0.16)], 0.06),
            Self::Deafen => {
                soft(&[(0., 659.3, 0.08), (0.07, 493.9, 0.08), (0.14, 329.6, 0.2)], 0.06)
            }
            Self::Undeafen => {
                soft(&[(0., 329.6, 0.08), (0.07, 493.9, 0.08), (0.14, 659.3, 0.2)], 0.06)
            }
            Self::PushToTalkOn => soft(&[(0., 1318.5, 0.05)], 0.03),
            Self::PushToTalkOff => soft(&[(0., 987.8, 0.05)], 0.03),
            Self::UserJoin => bell(&[(0., 587.3, 0.18), (0.1, 880., 0.35)], 0.07),
            Self::UserLeave => bell(&[(0., 880., 0.18), (0.1, 587.3, 0.35)], 0.07),
            Self::Disconnect => {
                bell(&[(0., 659.3, 0.14), (0.1, 440., 0.14), (0.2, 293.7, 0.4)], 0.07)
            }
            Self::IncomingRing => held(
                &[(0., 660., 0.15), (0.18, 880., 0.15), (0.45, 660., 0.15), (0.63, 880., 0.2)],
                0.09,
            ),
            Self::OutgoingRing => held(&[(0., 440., 1.5), (0., 480., 1.5)], 0.025),
        }
    }

    /// How long from one time to the next, for one that rings.
    pub fn every(self) -> Option<Duration> {
        match self {
            Self::IncomingRing => Some(Duration::from_secs(3)),
            Self::OutgoingRing => Some(Duration::from_secs(4)),
            _ => None,
        }
    }

    /// All of it, once, `loudness` being 1 for as loud as it's meant.
    pub fn samples(self, loudness: f32) -> Vec<f32> {
        let tone = self.tone();
        let end = tone.notes.iter().map(|(from, _, long)| from + long).fold(0., f32::max);
        let mut all = vec![0.; (end * RATE).ceil() as usize];
        for &(from, hertz, long) in tone.notes {
            for (at, sample) in all.iter_mut().skip((from * RATE) as usize).enumerate() {
                let gone = at as f32 / RATE;
                if gone >= long {
                    break;
                }
                let turned = (gone * hertz).fract();
                let wave = match tone.wave {
                    Wave::Sine => (turned * TAU).sin(),
                    // Up from the middle, as a sine is.
                    Wave::Triangle => 1. - 4. * ((turned + 0.25).fract() - 0.5).abs(),
                };
                *sample += wave * tone.shape.level(gone, long, tone.volume) * loudness;
            }
        }
        all
    }
}

impl Shape {
    fn level(self, gone: f32, long: f32, volume: f32) -> f32 {
        /// As good as nothing.
        const NOTHING: f32 = 0.0001;
        let (comes, goes) = match self {
            Self::Bell => (0.008, long - 0.008),
            Self::Flat => (0.02, 0.05),
        };
        if gone < comes {
            return volume * gone / comes;
        }
        match self {
            Self::Bell => volume * (NOTHING / volume).powf((gone - comes) / goes),
            Self::Flat => volume * ((long - gone) / goes).min(1.),
        }
    }
}

/// `soundPrefs`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Choice {
    volume: Option<f32>,
    #[serde(deserialize_with = "those_known")]
    off: BTreeSet<Sound>,
}

/// A newer version's others are left out.
fn those_known<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeSet<Sound>, D::Error> {
    let Value::Array(all) = Value::deserialize(from)? else { return Ok(BTreeSet::new()) };
    Ok(all.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect())
}

impl Choice {
    /// None if it isn't to be heard.
    pub fn loudness(&self, sound: Sound) -> Option<f32> {
        let volume = self.volume.unwrap_or(1.).clamp(0., 1.);
        (volume > 0. && !self.off.contains(&sound)).then_some(volume)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn loudest(samples: &[f32]) -> f32 {
        samples.iter().fold(0., |most, it| it.abs().max(most))
    }

    #[test]
    fn a_note_is_as_the_browser_plays_it() {
        // Its first turns, and how it fades: 0.0001 at its end.
        let off = Sound::PushToTalkOff.samples(1.);
        assert_eq!(off.len(), 2400);
        assert_eq!(off[0], 0.);
        let (start, end) = (&off[300..500], &off[2350..]);
        assert!((0.024..0.03).contains(&loudest(start)), "{}", loudest(start));
        assert!((0.00009..0.00013).contains(&loudest(end)), "{}", loudest(end));
        assert!((loudest(&Sound::PushToTalkOff.samples(0.5)) * 2. - loudest(&off)).abs() < 1e-6);
        // Two at once, held, and gone before the next ring.
        let ring = Sound::OutgoingRing.samples(1.);
        assert_eq!(ring.len(), 72_000);
        assert!((0.048..=0.0501).contains(&loudest(&ring[20_000..40_000])));
        assert!(loudest(&ring[71_990..]) < 0.0002);
        for ring in [Sound::IncomingRing, Sound::OutgoingRing] {
            let long = ring.samples(1.).len() as f32 / RATE;
            assert!(ring.every().is_some_and(|every| every.as_secs_f32() > long));
        }
    }

    #[test]
    fn only_what_is_wanted_is_heard() {
        let read = |json| serde_json::from_value::<Choice>(json).unwrap();
        assert_eq!(read(json!({})).loudness(Sound::Mute), Some(1.));
        let some = read(json!({ "volume": 0.4, "off": ["userJoin", "somethingNew", 3] }));
        assert_eq!(some.loudness(Sound::UserJoin), None);
        assert_eq!(some.loudness(Sound::UserLeave), Some(0.4));
        assert_eq!(read(json!({ "volume": 0 })).loudness(Sound::Mute), None);
        assert_eq!(read(json!({ "volume": 7, "off": 1 })).loudness(Sound::Mute), Some(1.));
        assert_eq!(read(serde_json::to_value(&some).unwrap()), some);
    }
}
