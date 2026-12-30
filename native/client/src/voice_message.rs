//! How loud each part of a voice message is (`services/voiceMessage.js`), measured while it's recorded.

/// The longest there is, in seconds: it stops there and waits to be sent.
pub const LONGEST: f64 = 20. * 60.;
/// How many times a second it's measured.
pub const MEASURED: usize = 10;

/// How many parts a message says it for.
const PARTS: usize = 64;
/// One that's never louder than this stays low: near silence isn't drawn as if it were speech.
const QUIET: f64 = 0.015;

/// From 0 to 1, by the loudest of them.
pub fn heights(loud: &[f64]) -> Vec<f64> {
    let loudest = loud.iter().copied().fold(QUIET, f64::max);
    loud.iter().map(|it| (it.max(0.) / loudest).min(1.)).collect()
}

/// What goes along with it: a byte for each part of it. The average of each, so that the pauses between words show.
pub fn waveform(loud: &[f64]) -> Vec<u8> {
    if loud.is_empty() {
        return vec![0; PARTS];
    }
    let average = |part: usize| {
        let from = part * loud.len() / PARTS;
        let to = ((part + 1) * loud.len() / PARTS).max(from + 1);
        let part = &loud[from..to];
        (part.iter().map(|it| it * it).sum::<f64>() / part.len() as f64).sqrt()
    };
    let parts: Vec<_> = (0..PARTS).map(average).collect();
    heights(&parts).into_iter().map(|height| (height * 255. + 0.5).floor() as u8).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn they_are_as_high_as_todays() {
        let all: Vec<Value> =
            serde_json::from_str(include_str!("../../vectors/data/voice.json")).unwrap();
        assert!(all.len() > 5);
        for one in all {
            let loud: Vec<f64> = serde_json::from_value(one["loud"].clone()).unwrap();
            let theirs: Vec<u8> = serde_json::from_value(one["waveform"].clone()).unwrap();
            assert_eq!(waveform(&loud), theirs, "{} of them", loud.len());
            let theirs: Vec<f64> = serde_json::from_value(one["heights"].clone()).unwrap();
            // Reading them as JSON rounds the last digit.
            let near = heights(&loud).iter().zip(&theirs).all(|(a, b)| (a - b).abs() < 1e-12);
            assert!(near && theirs.len() == loud.len(), "{} of them", loud.len());
        }
    }
}
