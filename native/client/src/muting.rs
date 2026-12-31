//! Whether somebody's heard, and hears the others, in every call and voice channel (`voicePrefs` in
//! `client/src/voice/voiceClient.js`). It stays from one to the next.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Muting {
    is_muted: bool,
    is_deafened: bool,
}

impl Muting {
    /// By themselves, not as they hear nobody.
    pub(crate) fn is_muted(self) -> bool {
        self.is_muted
    }

    /// Nobody hears them: whoever hears nobody isn't heard either.
    pub fn is_silent(self) -> bool {
        self.is_muted || self.is_deafened
    }

    pub fn is_deafened(self) -> bool {
        self.is_deafened
    }

    /// Being heard again is hearing the others again too.
    pub fn toggle_silent(&mut self) {
        *self = Self { is_muted: !self.is_silent(), is_deafened: false };
    }

    /// Whether they were muted before stays.
    pub fn toggle_deafened(&mut self) {
        self.is_deafened = !self.is_deafened;
    }

    /// Their microphone can't be used.
    pub fn mute(&mut self) {
        self.is_muted = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn being_heard_is_hearing_too() {
        let mut now = Muting::default();
        let is = |now: Muting| (now.is_silent(), now.is_deafened());
        now.toggle_silent();
        assert_eq!(is(now), (true, false));
        now.toggle_deafened();
        assert_eq!(is(now), (true, true));
        // They were muted before.
        now.toggle_deafened();
        assert_eq!(is(now), (true, false));
        now.toggle_deafened();
        now.toggle_silent();
        assert_eq!(is(now), (false, false));
        now.toggle_deafened();
        now.toggle_deafened();
        assert_eq!(is(now), (false, false));
        now.mute();
        now.mute();
        assert_eq!(is(now), (true, false));
    }
}
