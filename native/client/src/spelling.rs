//! Spellcheck: which words of a text are checked, whether they're right, and which are underlined
//! while it's being typed (client/src/spellcheck).

use std::{ops::Range, sync::LazyLock};

use regex::Regex;

use crate::editor::preview::{Block, Line, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    British,
    American,
}

/// A language's dictionary, read. Making one takes a few milliseconds.
pub struct Speller(spellbook::Dictionary);

impl Speller {
    pub fn new(language: Language) -> Self {
        macro_rules! dictionary {
            ($name:literal, $ending:literal) => {
                include_str!(concat!("../../assets/dictionaries/", $name, $ending))
            };
        }
        let (rules, words) = match language {
            Language::British => (dictionary!("en-GB", ".aff"), dictionary!("en-GB", ".dic")),
            Language::American => (dictionary!("en-US", ".aff"), dictionary!("en-US", ".dic")),
        };
        let read = spellbook::Dictionary::new(rules, words);
        Self(read.expect("the program's own dictionaries, which the tests read"))
    }

    pub fn is_right(&self, word: &str) -> bool {
        self.0.check(word)
    }
}

fn pattern(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of our own")
}

/// Letters (with accents), joined by apostrophes: don't, o’clock.
static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{L}\p{M}]+(?:['’][\p{L}\p{M}]+)*"));
/// JavaScript's `\S`, which has U+FEFF as a space and U+0085 not.
static LINK_OR_ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    let link = r"(?i)(?:https?://|www\.)X+|X+@X+\.X+";
    pattern(&link.replace('X', r"[[\S\x{85}]--\x{feff}]"))
});
static DIGIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\p{N}$"));

/// The words of a line that are checked. As a browser does, what isn't a plain word is left alone:
/// links and addresses, @mentions, #channels, :emoji:, anything with digits or underscores,
/// ACRONYMS, mixedCase and single letters.
pub fn words(line: &str) -> Vec<Range<usize>> {
    let skipped: Vec<_> = LINK_OR_ADDRESS.find_iter(line).map(|link| link.range()).collect();
    let is_glue = |c: char| c == '_' || DIGIT.is_match(c.encode_utf8(&mut [0; 4]));
    let is_checked = |word: &Range<usize>| {
        let before = line[..word.start].chars().next_back();
        let after = line[word.end..].chars().next();
        let mut rest = line[word.clone()].chars();
        rest.next();
        let rest = rest.as_str();
        !(skipped.iter().any(|link| word.start < link.end && word.end > link.start)
            || before.is_some_and(is_glue)
            || after.is_some_and(is_glue)
            || matches!(before, Some('@' | '#'))
            || (before == Some(':') && after == Some(':'))
            || rest.is_empty()
            || rest != rest.to_lowercase())
    };
    WORD.find_iter(line).map(|word| word.range()).filter(is_checked).collect()
}

struct Mark {
    range: Range<usize>,
    /// As it was when it was checked.
    word: Box<str>,
}

/// What's underlined in a text that's being edited.
#[derive(Default)]
pub struct Misspelled {
    text: String,
    marks: Vec<Mark>,
}

impl Misspelled {
    /// Places in the text, in order.
    pub fn ranges(&self) -> impl Iterator<Item = &Range<usize>> {
        self.marks.iter().map(|mark| &mark.range)
    }

    /// After an edit: what's underlined stays so, wherever it went, until it's checked.
    pub fn follow(&mut self, text: &str) {
        let same = |(a, b): &(char, char)| a == b;
        let start = self.text.chars().zip(text.chars()).take_while(same);
        let start: usize = start.map(|(c, _)| c.len_utf8()).sum();
        let ends = self.text[start..].chars().rev().zip(text[start..].chars().rev());
        let end: usize = ends.take_while(same).map(|(c, _)| c.len_utf8()).sum();
        let (old_end, new_end) = (self.text.len() - end, text.len() - end);
        self.marks.retain_mut(|Mark { range, .. }| {
            if range.start >= old_end {
                range.start = range.start - old_end + new_end;
            } else if range.start > start {
                range.start = new_end;
            }
            if range.end >= old_end && range.end > start {
                range.end = range.end - old_end + new_end;
            } else if range.end > start {
                range.end = start;
            }
            range.start < range.end
        });
        text.clone_into(&mut self.text);
    }

    /// Checks every word outside code. `lines`: how each line of the text shows. The word the
    /// `cursor` is right after is still being typed: only underlined if it already was. Says whether
    /// anything changed. Without a speller nothing is underlined.
    pub fn check<'a>(
        &mut self,
        lines: impl Iterator<Item = &'a Line>,
        cursor: Option<usize>,
        speller: Option<&Speller>,
    ) -> bool {
        let mut marks = Vec::new();
        if let Some(speller) = speller {
            let mut start = 0;
            for (text, line) in self.text.split('\n').zip(lines) {
                if !matches!(line.block, Some(Block::Code { .. })) {
                    for word in words(text) {
                        let is_code = line.spans.iter().any(|(range, style)| {
                            *style == Style::Code
                                && word.start < range.end
                                && word.end > range.start
                        });
                        let (range, word) = (start + word.start..start + word.end, &text[word]);
                        let is_typed = || {
                            let was = |mark: &Mark| mark.range == range && *mark.word == *word;
                            cursor == Some(range.end) && !self.marks.iter().any(was)
                        };
                        if !is_code && !speller.is_right(word) && !is_typed() {
                            marks.push(Mark { range, word: word.into() });
                        }
                    }
                }
                start += text.len() + 1;
            }
        }
        let changed = !marks.iter().map(|mark| &mark.range).eq(self.ranges());
        self.marks = marks;
        changed
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::editor::{preview::preview, to_utf16};

    /// Made by vectors/spelling.mjs: what today's app says.
    const VECTORS: &str = include_str!("../../vectors/data/spelling.json");

    #[test]
    fn checks_the_same_words_as_today() {
        let vectors: Value = serde_json::from_str(VECTORS).unwrap();
        for case in vectors["found"].as_array().unwrap() {
            let text = case[0].as_str().unwrap();
            let found = words(text).into_iter();
            let found =
                found.map(|r| Value::from(vec![to_utf16(text, r.start), to_utf16(text, r.end)]));
            assert_eq!(Value::Array(found.collect()), case[1], "{text:?}");
        }
    }

    #[test]
    fn finds_the_same_words_wrong_as_today() {
        let vectors: Value = serde_json::from_str(VECTORS).unwrap();
        for (name, language) in [("en-GB", Language::British), ("en-US", Language::American)] {
            let speller = Speller::new(language);
            for (kind, is_right) in [("right", true), ("wrong", false)] {
                for word in vectors["checked"][name][kind].as_array().unwrap() {
                    let word = word.as_str().unwrap();
                    assert_eq!(speller.is_right(word), is_right, "{word:?} in {name}");
                }
            }
        }
    }

    #[test]
    fn underlines_what_isnt_being_typed() {
        let speller = Speller::new(Language::British);
        let mut misspelled = Misspelled::default();
        // The text, where the cursor is, and what's underlined before and after it's checked.
        for (text, cursor, before, after) in [
            ("a wrold", Some(7), &[][..], &[][..]),
            ("a wrold ", Some(8), &[], &["wrold"]),
            // Back at its end: it was already underlined.
            ("a wrold", Some(7), &["wrold"], &["wrold"]),
            ("so a wrold", Some(3), &["wrold"], &["wrold"]),
            ("so a wrolds", Some(11), &["wrold"], &[]),
            ("so a wrolds", None, &[], &["wrolds"]),
            ("so a wroXlds", Some(9), &["wroXlds"], &[]),
            ("teh `wrold`\n```\nwrold\n```\nwrold", None, &[], &["teh", "wrold"]),
            ("teh", None, &["teh"], &["teh"]),
            ("", None, &[], &[]),
        ] {
            let shown = |misspelled: &Misspelled| {
                misspelled.ranges().map(|range| text[range.clone()].to_owned()).collect::<Vec<_>>()
            };
            misspelled.follow(text);
            assert_eq!(shown(&misspelled), before, "{text:?} before");
            misspelled.check(preview(text).iter(), cursor, Some(&speller));
            assert_eq!(shown(&misspelled), after, "{text:?} after");
        }
        // Turned off.
        misspelled.follow("teh");
        assert!(misspelled.check(preview("teh").iter(), None, Some(&speller)));
        assert!(misspelled.check(preview("teh").iter(), None, None));
        assert_eq!(misspelled.ranges().count(), 0);
    }
}
