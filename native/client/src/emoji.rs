//! Emoji in text: which parts to draw in the emoji font, as the React app's stylesheet does
//! (client/src/assets/css/twemoji-font.css).

use std::ops::Range;

include!(concat!(env!("OUT_DIR"), "/emoji.rs"));

pub(crate) fn is_emoji(character: char) -> bool {
    let code = u32::from(character);
    let after = RANGES.partition_point(|(first, _)| *first <= code);
    after > 0 && code <= RANGES[after - 1].1
}

/// The stretches of `text` that are emoji, in bytes. Joined ones (families, flags, skin tones) are
/// one stretch, so the font can join them.
pub fn emoji_ranges(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut characters = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, first) = characters.find(|(_, c)| is_emoji(*c))?;
        let mut end = start + first.len_utf8();
        while let Some((at, c)) = characters.next_if(|(_, c)| is_emoji(*c)) {
            end = at + c.len_utf8();
        }
        Some(start..end)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        emoji_ranges(text).map(|range| &text[range]).collect()
    }

    #[test]
    fn finds_whole_emoji_and_nothing_else() {
        assert_eq!(found("Tonight? 🎉 ok 🍕🍕!"), ["🎉", "🍕🍕"]);
        assert_eq!(found("👨‍👩‍👧‍👦"), ["👨‍👩‍👧‍👦"]);
        assert_eq!(found("🏳️‍🌈 🇯🇵 👋🏽"), ["🏳️‍🌈", "🇯🇵", "👋🏽"]);
        assert_eq!(found("1 # * © ® é 雪 สวัสดี Привет"), [""; 0]);
        assert_eq!(found(""), [""; 0]);
    }

    #[test]
    fn ranges_are_in_order() {
        assert!(RANGES.iter().all(|(first, last)| first <= last));
        assert!(RANGES.windows(2).all(|pair| pair[0].1 < pair[1].0));
    }
}
