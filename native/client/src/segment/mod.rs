//! Where text may go on to the next line, and where its words are, in every language the app is
//! used in: what Chrome does, as today's app relies on it.

use std::sync::LazyLock;

use icu_segmenter::{
    LineSegmenter, LineSegmenterBorrowed, WordSegmenter,
    options::{LineBreakOptions, LineBreakStrictness, WordBreakInvariantOptions},
};

use unicode_bidi::{BidiInfo, Level};

mod dictionary;

/// Every place in `text` (one line of it) where a new row may start.
pub fn line_breaks(text: &str) -> Vec<usize> {
    static RULES: LazyLock<LineSegmenterBorrowed<'static>> = LazyLock::new(|| {
        let mut options = LineBreakOptions::default();
        options.strictness = Some(LineBreakStrictness::Normal);
        LineSegmenter::new_for_non_complex_scripts(options)
    });
    let bytes = text.as_bytes();
    if text.is_ascii() {
        return (1..text.len()).filter(|at| breaks_ascii(bytes, *at)).collect();
    }
    let mut breaks: Vec<usize> = RULES
        .segment_str(text)
        .filter(|at| 0 < *at && *at < text.len() && !is_between_ascii(bytes, *at))
        .collect();
    breaks.extend(
        (1..text.len()).filter(|at| is_between_ascii(bytes, *at) && breaks_ascii(bytes, *at)),
    );
    for (range, script) in dictionary::stretches(text) {
        // Chinese and Japanese lines may break anywhere, words or not.
        if script != dictionary::Script::ChineseOrJapanese {
            let words = dictionary::words(&text[range.clone()], script);
            breaks.extend(words.into_iter().map(|at| range.start + at));
        }
    }
    breaks.sort_unstable();
    breaks.dedup();
    breaks
}

fn is_between_ascii(bytes: &[u8], at: usize) -> bool {
    bytes[at - 1].is_ascii() && bytes[at].is_ascii()
}

/// Between two ASCII characters Chrome has rules of its own, which keep web addresses and the
/// like in one piece more than Unicode's do.
fn breaks_ascii(bytes: &[u8], at: usize) -> bool {
    let (before, after) = (bytes[at - 1], bytes[at]);
    let is_space = |byte: u8| byte == b' ' || byte == b'\t';
    match before {
        _ if is_space(after) => false,
        _ if is_space(before) => true,
        // Not in "-5", but in "2026-12".
        b'-' if after.is_ascii_digit() => at > 1 && bytes[at - 2].is_ascii_alphanumeric(),
        b'-' => !b"!$),./:;?]}".contains(&after),
        b'?' => !b"!\"'),./:;?]}".contains(&after),
        b'$' | b'\'' | b'(' | b'/' | b'<' | b'@' | b'[' | b'^' | b'_' | b'`' | b'{' => false,
        _ => !before.is_ascii_alphanumeric() && b"(<[{".contains(&after),
    }
}

/// Where the words, spaces and signs of `text` start, after the first.
pub fn words(text: &str) -> Vec<usize> {
    let rules = WordSegmenter::new_for_non_complex_scripts(WordBreakInvariantOptions::default());
    let stretches = dictionary::stretches(text);
    let mut inside = stretches.iter().peekable();
    let mut words: Vec<usize> = rules
        .segment_str(text)
        .filter(|at| {
            while inside.next_if(|(range, _)| range.end <= *at).is_some() {}
            0 < *at && *at < text.len() && inside.peek().is_none_or(|(range, _)| *at <= range.start)
        })
        .collect();
    for (range, script) in stretches {
        let found = dictionary::words(&text[range.clone()], script);
        words.extend(found.into_iter().map(|at| range.start + at));
    }
    // Chrome's words end at a dot, except in numbers.
    for (dot, _) in text.match_indices('.') {
        let is_letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
        if is_letter(text[..dot].chars().next_back()) && is_letter(text[dot + 1..].chars().next()) {
            words.extend([dot, dot + 1]);
        }
    }
    words.sort_unstable();
    words.dedup();
    words
}

/// Which way the characters of a line go, by Unicode's rules, in a line that starts at the left as all of today's do.
pub struct Directions(Vec<Level>);

impl Directions {
    /// None if all of `text` (one line) goes from left to right, as most does.
    pub fn new(text: &str) -> Option<Self> {
        let may_go_back = |c| {
            matches!(c, '\u{590}'..='\u{8ff}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                | '\u{fb1d}'..='\u{fefc}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
        };
        if text.is_ascii() || !text.contains(may_go_back) {
            return None;
        }
        // The signs that turn letters round whatever they are only set them apart here: with them "gpj.exe" can be
        // made to look like "exe.jpg".
        let text = text.replace('\u{202e}', "\u{202b}").replace('\u{202d}', "\u{202a}");
        let levels = BidiInfo::new(&text, Some(Level::ltr())).levels;
        levels.iter().any(Level::is_rtl).then_some(Self(levels))
    }

    pub fn goes_back(&self, at: usize) -> bool {
        self.0.get(at).is_some_and(Level::is_rtl)
    }

    /// Where it changes.
    pub fn changes(&self) -> impl Iterator<Item = usize> {
        self.0.windows(2).enumerate().filter(|(_, pair)| pair[0] != pair[1]).map(|(at, _)| at + 1)
    }

    /// The pieces of a row as they're seen from the left. `starts`: where each starts in the text, or None for
    /// spaces at the row's end, which go to its end whatever is before them.
    pub fn seen(&self, starts: &[Option<usize>]) -> Vec<usize> {
        let level = |at: &Option<usize>| at.and_then(|at| self.0.get(at).copied());
        let levels: Vec<Level> =
            starts.iter().map(|at| level(at).unwrap_or(Level::ltr())).collect();
        BidiInfo::reorder_visual(&levels)
    }
}

/// A character, or an object, in a line that isn't wrapped yet.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub at: usize,
    pub x: f32,
    pub is_space: bool,
}

/// Where each row after the first starts, when `places` (ending at `end`) go into `width`.
/// `breaks`: from `line_breaks`. A word wider than a row is cut; spaces may stick out.
pub fn wrap(places: &[Place], end: f32, breaks: &[usize], width: f32) -> Vec<usize> {
    // What adding up widths in f32 may be off by.
    const SLACK: f32 = 0.05;
    let mut rows = Vec::new();
    let mut breaks = breaks.iter().peekable();
    let mut row = 0;
    let mut last_break = 0;
    for (i, place) in places.iter().enumerate() {
        while breaks.next_if(|at| **at < place.at).is_some() {}
        if breaks.next_if(|at| **at == place.at).is_some() {
            last_break = i;
        }
        let right = places.get(i + 1).map_or(end, |next| next.x);
        while !place.is_space && i > row && right - places[row].x > width + SLACK {
            row = if last_break > row { last_break } else { i };
            rows.push(places[row].at);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use unicode_segmentation::UnicodeSegmentation;

    use super::*;
    use crate::editor::{OBJECT, from_utf16};

    fn show(text: &str, cuts: &[usize]) -> String {
        let mut all = vec![0];
        all.extend(cuts);
        all.push(text.len());
        all.windows(2).map(|at| &text[at[0]..at[1]]).collect::<Vec<_>>().join("|")
    }

    /// Made by vectors/breaks.mjs: what Chrome does.
    fn each_vector(kind: &str, mut check: impl FnMut(&str, String)) {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../../../vectors/data/breaks.json")).unwrap();
        assert!(cases.len() > 15);
        for case in cases {
            let text = case["text"].as_str().unwrap();
            let cuts = case[kind].as_array().unwrap().iter();
            let cuts: Vec<_> = cuts
                .map(|at| from_utf16(text, usize::try_from(at.as_u64().unwrap()).unwrap()))
                .collect();
            check(text, show(text, &cuts));
        }
    }

    #[test]
    fn lines_break_where_chrome_breaks_them() {
        let mut wrong = String::new();
        each_vector("lines", |text, today| {
            let ours = show(text, &line_breaks(text));
            // Chrome may leave a comma after a mention alone at the start of a row; we don't.
            if ours != today && !text.contains(OBJECT) {
                wrong += &format!("\n today {today}\n ours  {ours}");
            }
        });
        assert!(wrong.is_empty(), "{wrong}");
    }

    #[test]
    fn words_are_what_chrome_selects() {
        let mut wrong = String::new();
        each_vector("words", |text, today| {
            let ours = show(text, &words(text));
            if ours != today {
                wrong += &format!("\n today {today}\n ours  {ours}");
            }
        });
        assert!(wrong.is_empty(), "{wrong}");
    }

    #[test]
    fn signs_stay_with_the_mention_before_them() {
        let text = "\u{fffc}\u{fffc}, hi (\u{fffc})! a\u{fffc}b";
        assert_eq!(
            show(text, &line_breaks(text)),
            "\u{fffc}|\u{fffc}, |hi |(\u{fffc})! |a|\u{fffc}|b"
        );
    }

    /// Every character ten wide.
    fn rows(text: &str, width: f32) -> String {
        let mut x = 0.;
        let mut places = Vec::new();
        for (at, letter) in text.grapheme_indices(true) {
            places.push(Place { at, x, is_space: letter == " " });
            x += 10.;
        }
        show(text, &wrap(&places, x, &line_breaks(text), width))
    }

    /// The pieces between the changes, as they're seen.
    fn seen(text: &str) -> Option<String> {
        let directions = Directions::new(text)?;
        let mut cuts = vec![0];
        cuts.extend(directions.changes());
        let starts: Vec<_> = cuts.iter().copied().map(Some).collect();
        cuts.push(text.len());
        let pieces: Vec<_> = cuts.windows(2).map(|at| &text[at[0]..at[1]]).collect();
        Some(
            directions.seen(&starts).into_iter().map(|at| pieces[at]).collect::<Vec<_>>().join("|"),
        )
    }

    #[test]
    fn right_to_left() {
        assert_eq!(seen("Hello, สวัสดี 日本"), None);
        assert_eq!(seen("a שלום b").as_deref(), Some("a |שלום| b"));
        assert_eq!(seen("שלום 12 שלום!").as_deref(), Some(" שלום|12|שלום |!"));
        // A name that would end in "exe.jpg".
        assert_eq!(seen("a\u{202e}gpj.exe"), None);
    }

    #[test]
    fn wraps() {
        assert_eq!(rows("one two three", 60.), "one |two |three");
        assert_eq!(rows("one two three", 70.), "one two |three");
        assert_eq!(rows("one   two", 30.), "one   |two");
        assert_eq!(rows("abcdefgh ij", 30.), "abc|def|gh |ij");
        assert_eq!(rows("a bcdefgh", 30.), "a |bcd|efg|h");
        assert_eq!(rows("ไปกินข้าวกันไหม", 50.), "ไปกิน|ข้าวกัน|ไหม");
        assert_eq!(rows("👋🏽👋🏽👋🏽", 5.), "👋🏽|👋🏽|👋🏽");
        assert_eq!(rows("", 5.), "");
        assert_eq!(rows("fits", f32::INFINITY), "fits");
    }
}
