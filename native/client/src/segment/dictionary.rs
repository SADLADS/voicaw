//! Words in writing that doesn't put spaces between them, with ICU's dictionaries. ICU4X's own
//! way takes the longest word each time and gets stuck (ดี|มาก "very good" as ดีม|า|ก); this takes
//! the best way through the whole stretch, as Chrome does.

use std::ops::Range;

use icu_provider::prelude::*;
use icu_segmenter::provider::{
    Baked, DictionaryBreakData, SegmenterDictionaryAutoV2, SegmenterDictionaryExtendedV2,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Burmese,
    ChineseOrJapanese,
    Khmer,
    Lao,
    Thai,
}

impl Script {
    /// Their digits aren't part of words.
    fn of(c: char) -> Option<Self> {
        Some(match c {
            '\u{e01}'..='\u{e3a}' | '\u{e40}'..='\u{e4e}' => Self::Thai,
            '\u{e81}'..='\u{ece}' | '\u{edc}'..='\u{edf}' => Self::Lao,
            '\u{1000}'..='\u{103f}' | '\u{1050}'..='\u{108f}' | '\u{109a}'..='\u{109f}' => {
                Self::Burmese
            }
            '\u{1780}'..='\u{17d3}' | '\u{17d7}' | '\u{17dc}' | '\u{17dd}' => Self::Khmer,
            '\u{3005}'
            | '\u{3041}'..='\u{309f}'
            | '\u{30a1}'..='\u{30fa}'
            | '\u{30fc}'..='\u{30ff}'
            | '\u{31f0}'..='\u{31ff}'
            | '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{ff66}'..='\u{ff9f}'
            | '\u{20000}'..='\u{3ffff}' => Self::ChineseOrJapanese,
            _ => return None,
        })
    }

    fn dictionary(self) -> Option<&'static DictionaryBreakData<'static>> {
        let name = match self {
            Self::Burmese => "burmesedict",
            Self::ChineseOrJapanese => "cjdict",
            Self::Khmer => "khmerdict",
            Self::Lao => "laodict",
            Self::Thai => "thaidict",
        };
        let name = DataMarkerAttributes::try_from_str(name).ok()?;
        let request = DataRequest {
            id: DataIdentifierBorrowed::for_marker_attributes(name),
            ..DataRequest::default()
        };
        if self == Self::ChineseOrJapanese {
            let found: DataResponse<SegmenterDictionaryAutoV2> = Baked.load(request).ok()?;
            found.payload.get_static()
        } else {
            let found: DataResponse<SegmenterDictionaryExtendedV2> = Baked.load(request).ok()?;
            found.payload.get_static()
        }
    }
}

/// The stretches of `text` that need a dictionary.
pub fn stretches(text: &str) -> Vec<(Range<usize>, Script)> {
    let mut found: Vec<(Range<usize>, Script)> = Vec::new();
    for (at, c) in text.char_indices() {
        let Some(script) = Script::of(c) else { continue };
        let end = at + c.len_utf8();
        match found.last_mut() {
            Some((range, last)) if range.end == at && *last == script => range.end = end,
            _ => found.push((at..end, script)),
        }
    }
    found
}

/// Longer than any word there is; what isn't a word costs this much.
const LONGEST: usize = 20;
const UNKNOWN: u32 = 255;

/// Where the words in one stretch start, after the first.
pub fn words(text: &str, script: Script) -> Vec<usize> {
    let Some(dictionary) = script.dictionary() else { return Vec::new() };
    let letters: Vec<usize> =
        text.grapheme_indices(true).map(|(at, _)| at).chain([text.len()]).collect();
    let last = letters.len() - 1;
    // From each letter on: what the cheapest words cost, and where the first of them ends. Of two
    // equally good ways, the one whose first word is longer.
    let mut ways = vec![(0, last); letters.len()];
    for from in (0..last).rev() {
        let mut best = (u32::MAX, last);
        let mut offer = |length: usize, cost: u32| {
            let cost = cost + ways[from + length].0;
            if cost < best.0 || (cost == best.0 && from + length > best.1) {
                best = (cost, from + length);
            }
        };
        let mut alone = false;
        matches(dictionary, text, &letters[from..], |length, cost| {
            alone |= length == 1;
            // The Japanese and Chinese words say how common they are; of the others, few and
            // long ones are best.
            offer(length, if script == Script::ChineseOrJapanese { cost } else { 1 });
        });
        if !alone {
            offer(1, UNKNOWN);
        }
        if let Some(length) = katakana(text, &letters, from) {
            // Mostly names and foreign words, not in the dictionary: likelier the nearer four.
            const COSTS: [u32; 9] = [8192, 984, 408, 240, 204, 252, 300, 372, 480];
            offer(length, *COSTS.get(length).unwrap_or(&COSTS[0]));
        }
        ways[from] = best;
    }
    let mut starts = Vec::new();
    let mut at = ways[0].1;
    while at < last {
        starts.push(letters[at]);
        at = ways[at].1;
    }
    // "And so on" and the repeat mark belong to the word they follow.
    starts.retain(|at| !text[*at..].starts_with(['ๆ', 'ฯ', 'ໆ', 'ៗ']));
    starts
}

/// Calls `found` with each dictionary word starting at the first of `letters`: how many letters
/// long, and its cost.
fn matches(
    dictionary: &DictionaryBreakData,
    text: &str,
    letters: &[usize],
    mut found: impl FnMut(usize, u32),
) {
    let letters = letters.windows(2).take(LONGEST).map(|at| &text[at[0]..at[1]]);
    match dictionary {
        DictionaryBreakData::Char16Trie(words) => {
            let mut cursor = words.cursor();
            for (i, letter) in letters.enumerate() {
                letter.chars().for_each(|c| cursor.step(c));
                if let Some(cost) = cursor.value() {
                    found(i + 1, u32::try_from(cost).unwrap_or(UNKNOWN));
                }
                if cursor.is_empty() {
                    return;
                }
            }
        }
        DictionaryBreakData::ZeroTrie { alphabet, trie } => {
            let mut cursor = trie.cursor();
            for (i, letter) in letters.enumerate() {
                for c in letter.chars() {
                    let place = alphabet.position32(c.into()).and_then(|at| u8::try_from(at).ok());
                    cursor.step(place.unwrap_or(u8::MAX));
                }
                if cursor.take_value().is_some() {
                    found(i + 1, 1);
                }
                if cursor.is_empty() {
                    return;
                }
            }
        }
    }
}

/// How long the run of katakana starting at letter `from` is, if one starts there.
fn katakana(text: &str, letters: &[usize], from: usize) -> Option<usize> {
    let is = |at: usize| {
        let mut letter = text[letters[at]..letters[at + 1]].chars();
        letter.all(|c| matches!(c, '\u{30a1}'..='\u{30fa}' | '\u{30fc}'..='\u{30fe}' | '\u{ff66}'..='\u{ff9f}'))
    };
    if from > 0 && is(from - 1) {
        return None;
    }
    let length = (from..letters.len() - 1).take_while(|at| is(*at)).count();
    (length > 0).then_some(length)
}
