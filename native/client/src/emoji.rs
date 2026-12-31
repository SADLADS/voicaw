//! Emoji in text: which parts to draw in the emoji font, as the React app's stylesheet does
//! (client/src/assets/css/twemoji-font.css).

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

mod all;
mod used;

pub use all::{Emoji, KINDS, by_id, code_of, custom, find, search};
pub use used::{Quick, Used};

/// One of a guild's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub id: String,
    pub name: String,
    /// What the guild's called.
    pub guild: String,
}

include!(concat!(env!("OUT_DIR"), "/emoji.rs"));
include!(concat!(env!("OUT_DIR"), "/emoji_names.rs"));

fn look_up(table: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    let at = table.binary_search_by_key(&key, |(key, _)| key).ok()?;
    Some(table[at].1)
}

/// What `:name:` in a message stands for.
pub fn named(name: &str) -> Option<&'static str> {
    look_up(&NAMES, name)
}

/// The most characters one emoji has.
const LONGEST: usize = 10;

/// The first emoji in `text` that there's a picture of: where, and its id. One that's joined together is found whole.
pub fn first_drawn(text: &str) -> Option<(Range<usize>, &'static str)> {
    text.char_indices().find_map(|(start, first)| {
        let from = &text[start..];
        // Most text is told by its first characters: ASCII only begins those of digits' keys, `1\u{fe0f}\u{20e3}`.
        if first.is_ascii() && from[1..].chars().next().is_none_or(|next| next.is_ascii()) {
            return None;
        }
        let ends = from.char_indices().map(|(at, c)| at + c.len_utf8()).take(LONGEST);
        // An array on the stack: this runs for every character of every message.
        let mut all = [0; LONGEST];
        let mut count = 0;
        for end in ends {
            all[count] = end;
            count += 1;
        }
        let found = |end: &usize| look_up(&DRAWN, &from[..*end]).map(|id| (start..start + end, id));
        all[..count].iter().rev().find_map(found)
    })
}

/// The most emoji a message shows large.
const MOST_LARGE: usize = 27;

/// Whether a message is nothing but emoji (and not too many), which are shown large.
pub fn is_only_emoji(text: &str) -> bool {
    static CUSTOM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("<:[A-Za-z0-9_]{2,32}:[0-9]+>").expect("a pattern"));
    // Every emoji has something that's not ASCII.
    if text.is_ascii() && !text.contains("<:") {
        return false;
    }
    let mut count = CUSTOM.find_iter(text).count();
    let rest = CUSTOM.replace_all(text, " ");
    let mut rest = rest.as_ref();
    while let Some((found, _)) = first_drawn(rest) {
        if !rest[..found.start].trim().is_empty() {
            return false;
        }
        count += 1;
        rest = &rest[found.end..];
    }
    rest.trim().is_empty() && (1..=MOST_LARGE).contains(&count)
}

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
    fn the_tables_can_be_searched() {
        for table in [&NAMES[..], &DRAWN[..]] {
            assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0));
        }
        assert_eq!(DRAWN.iter().map(|(emoji, _)| emoji.chars().count()).max(), Some(LONGEST));
        assert_eq!(named("smile"), Some("😄"));
        assert_eq!(first_drawn("ab 👨‍👩‍👧‍👦!"), Some((3.."ab 👨‍👩‍👧‍👦".len(), "man-woman-girl-boy")));
    }

    #[test]
    fn ranges_are_in_order() {
        assert!(RANGES.iter().all(|(first, last)| first <= last));
        assert!(RANGES.windows(2).all(|pair| pair[0].1 < pair[1].0));
    }
}
