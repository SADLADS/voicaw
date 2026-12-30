use crate::FRAME;

/// Quieter than this (-50 dB) isn't talking.
const LEAST: f32 = 1e-5;
/// Frames it lasts after the last loud one: 250 ms, or it would flicker between words.
const HOLD: u32 = 25;

/// Whether somebody's talking, by their voice itself, as `client/src/voice/speaking.js` has it. Each voice has its own:
/// ours as it's sent, the others' as they come.
#[derive(Default)]
pub struct Speaking {
    before: f32,
    /// How many frames are left of it.
    left: u32,
}

impl Speaking {
    /// With the next 10 ms, whichever number of channels they have.
    pub fn hears(&mut self, frame: &[f32]) -> bool {
        debug_assert!(frame.len().is_multiple_of(FRAME));
        let now = frame.iter().map(|it| it * it).sum::<f32>() / frame.len().max(1) as f32;
        // Over 20 ms, so a click isn't a voice.
        let power = (now + self.before) / 2.;
        self.before = now;
        self.left = if power >= LEAST { HOLD } else { self.left.saturating_sub(1) };
        self.left > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lasts_between_words() {
        let mut speaking = Speaking::default();
        assert!(!speaking.hears(&[0.; FRAME]));
        // -51 and -49 dB.
        assert!(!(0..100).any(|_| speaking.hears(&[0.002_8; FRAME])));
        assert!((0..2).any(|_| speaking.hears(&[0.003_6; FRAME])));
        // The loud one still counts in the first of them.
        let lasts = (0..100).take_while(|_| speaking.hears(&[0.; 2 * FRAME])).count();
        assert!((24..=25).contains(&lasts), "{lasts}");
        assert!(!speaking.hears(&[0.; FRAME]));
    }
}
