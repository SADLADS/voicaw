//! Settings -> Voice & video: the microphone, the speakers, the camera, and what's done to somebody's voice before it's sent
//! (`client/src/voice/audioSettings.js`). It's about this computer, so it stays here.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::settings::{or_on, or_usual};

/// Which noise suppression.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Noise {
    #[default]
    Standard,
    /// It takes more of the computer.
    Strong,
    /// What browsers have of their own.
    Browser,
    Off,
}

/// When what the microphone hears is sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sent {
    /// While somebody speaks.
    Speech,
    /// While it's this loud, in dB: -100 is always.
    Loud(f64),
    /// While a key's held.
    Held,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Choice {
    /// By the system's names for them. None, or one that's gone: the system's own choice.
    #[serde(deserialize_with = "or_usual")]
    pub microphone: Option<String>,
    #[serde(deserialize_with = "or_usual")]
    pub speakers: Option<String>,
    /// Also so (`videoSettings.js`).
    #[serde(deserialize_with = "or_usual")]
    pub camera: Option<String>,
    #[serde(deserialize_with = "or_usual")]
    input_volume: Option<f32>,
    #[serde(deserialize_with = "or_usual")]
    output_volume: Option<f32>,
    /// What people play from a soundboard is heard.
    #[serde(deserialize_with = "or_on")]
    plays_sounds: bool,
    #[serde(deserialize_with = "or_usual")]
    sounds_volume: Option<f32>,
    /// And what they come into a voice channel with.
    #[serde(deserialize_with = "or_on")]
    plays_join_sounds: bool,
    #[serde(deserialize_with = "or_usual")]
    join_sounds_volume: Option<f32>,
    #[serde(deserialize_with = "or_on")]
    pub echo_cancelling: bool,
    #[serde(deserialize_with = "or_on")]
    pub automatic_gain: bool,
    #[serde(deserialize_with = "or_usual")]
    pub noise: Noise,
    /// Otherwise it's `sensitivity` that decides.
    #[serde(deserialize_with = "or_on")]
    opens_for_speech: bool,
    #[serde(deserialize_with = "or_usual")]
    sensitivity: Option<f64>,
    #[serde(deserialize_with = "or_usual")]
    is_push_to_talk: bool,
    /// Today's name for it: "KeyV", "Mouse4".
    #[serde(deserialize_with = "or_usual")]
    push_to_talk_key: Option<String>,
    #[serde(deserialize_with = "or_usual")]
    push_to_talk_delay: Option<u16>,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            microphone: None,
            speakers: None,
            camera: None,
            input_volume: None,
            output_volume: None,
            plays_sounds: true,
            sounds_volume: None,
            plays_join_sounds: true,
            join_sounds_volume: None,
            echo_cancelling: true,
            automatic_gain: true,
            noise: Noise::Standard,
            opens_for_speech: true,
            sensitivity: None,
            is_push_to_talk: false,
            push_to_talk_key: None,
            push_to_talk_delay: None,
        }
    }
}

impl Choice {
    /// Of the microphone: 1 is as it is, 2 the most.
    pub fn input_volume(&self) -> f32 {
        self.input_volume.unwrap_or(1.).clamp(0., 2.)
    }

    /// Of everybody else: 1 is the most.
    pub fn output_volume(&self) -> f32 {
        self.output_volume.unwrap_or(1.).clamp(0., 1.)
    }

    /// Of a soundboard's sounds, whether they're to be heard or not.
    pub fn sounds_volume(&self) -> f32 {
        Self::kind_volume(self.sounds_volume) * self.output_volume()
    }

    /// Of one that's played, or that somebody comes with: 0 if it isn't to be heard.
    pub fn played_volume(&self, is_join: bool) -> f32 {
        match is_join {
            true if self.plays_join_sounds => {
                Self::kind_volume(self.join_sounds_volume) * self.output_volume()
            }
            false if self.plays_sounds => self.sounds_volume(),
            _ => 0.,
        }
    }

    fn kind_volume(chosen: Option<f32>) -> f32 {
        chosen.unwrap_or(0.2).clamp(0., 1.)
    }

    pub fn sent(&self) -> Sent {
        match self.sensitivity {
            _ if self.is_push_to_talk => Sent::Held,
            _ if self.opens_for_speech => Sent::Speech,
            loud => Sent::Loud(loud.unwrap_or(-50.).clamp(-100., 0.)),
        }
    }

    /// What's held to talk, if that's what's chosen.
    pub fn held_key(&self) -> Option<&str> {
        self.push_to_talk_key.as_deref().filter(|_| self.is_push_to_talk)
    }

    /// How long it's still sent once the key's let go, so the last word isn't cut off.
    pub fn held_for(&self) -> Duration {
        Duration::from_millis(self.push_to_talk_delay.unwrap_or(20).min(2000).into())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read(json: Value) -> Choice {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn only_what_makes_sense_is_used() {
        let usual = Choice::default();
        assert_eq!(read(json!({})), usual);
        assert_eq!((usual.input_volume(), usual.output_volume()), (1., 1.));
        assert_eq!((usual.sent(), usual.held_key()), (Sent::Speech, None));
        assert_eq!(usual.held_for(), Duration::from_millis(20));
        let broken = json!({ "noise": "the future's", "echo_cancelling": 3, "speakers": 7, "push_to_talk_delay": -1 });
        assert_eq!(read(broken), usual);
        let much =
            read(json!({ "input_volume": 9, "output_volume": 9, "push_to_talk_delay": 9999 }));
        assert_eq!((much.input_volume(), much.output_volume()), (2., 1.));
        assert_eq!(much.held_for(), Duration::from_secs(2));
        assert_eq!(read(json!(much)), much);
    }

    #[test]
    fn each_kind_of_sound_is_as_loud_as_its_chosen() {
        let usual = Choice::default();
        assert_eq!((usual.played_volume(false), usual.played_volume(true)), (0.2, 0.2));
        let some = json!({ "output_volume": 0.5, "sounds_volume": 0.6, "plays_join_sounds": false, "join_sounds_volume": 1 });
        let some = read(some);
        assert!((some.played_volume(false) - 0.3).abs() < 1e-6);
        assert_eq!(some.played_volume(true), 0.);
        // Trying one is heard all the same.
        let off = read(json!({ "plays_sounds": false }));
        assert_eq!((off.played_volume(false), off.sounds_volume()), (0., 0.2));
    }

    #[test]
    fn a_key_decides_before_anything_else() {
        let mut json = json!({ "opens_for_speech": false, "push_to_talk_key": "KeyV" });
        let loud = read(json.clone());
        assert_eq!((loud.sent(), loud.held_key()), (Sent::Loud(-50.), None));
        json["sensitivity"] = json!(-300);
        assert_eq!(read(json.clone()).sent(), Sent::Loud(-100.));
        json["is_push_to_talk"] = json!(true);
        let held = read(json);
        assert_eq!((held.sent(), held.held_key()), (Sent::Held, Some("KeyV")));
    }
}
