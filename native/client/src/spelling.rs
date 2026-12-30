//! Spellcheck: which words of a text are checked, whether they're right, and which are underlined
//! while it's being typed (client/src/spellcheck).

use std::{ops::Range, sync::LazyLock};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::editor::preview::{Block, Line, Style};

mod own_words;
pub use own_words::OwnWords;

/// How many corrections are offered.
const OFFERED: usize = 5;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum Language {
    #[serde(rename = "en-GB")]
    British,
    #[serde(rename = "en-US")]
    American,
}

/// Settings -> Spellcheck.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Choice {
    pub is_off: bool,
    /// None: by the system's languages.
    pub language: Option<Language>,
}

impl Choice {
    /// Which one's checked, if any. `system`: the languages the computer's set to, the first one first. English other
    /// than American is British.
    pub fn resolve<'a>(self, system: impl IntoIterator<Item = &'a str>) -> Option<Language> {
        let of_system = || {
            system.into_iter().find_map(|tag| {
                // Linux has them as `en_GB.UTF-8`.
                let tag = tag.split('.').next()?.replace('_', "-").to_lowercase();
                match &*tag {
                    "en-us" => Some(Language::American),
                    "en" => Some(Language::British),
                    other => other.starts_with("en-").then_some(Language::British),
                }
            })
        };
        if self.is_off { None } else { self.language.or_else(of_system) }
    }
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

    /// What it may have been meant to be, the nearest first. It can take longer than a frame.
    pub fn corrections(&self, word: &str) -> Vec<String> {
        let mut found = Vec::new();
        self.0.suggest(word, &mut found);
        // Letters that are doubled and shouldn't be, or the other way round: the likeliest mistake, and in two places it
        // doesn't look for it.
        let mut likely = Vec::new();
        for one in doubled(word).into_iter().flat_map(|one| [doubled(&one), vec![one]].concat()) {
            if one != word && self.is_right(&one) && !likely.contains(&one) {
                likely.push(one);
            }
        }
        found.retain(|one| !likely.contains(one));
        found.splice(0..0, likely);
        // Of those as near, one that starts the same is likelier.
        let start = |word: &str| word.chars().next().map(|first| first.to_lowercase().to_string());
        found.sort_by_key(|one| start(one) != start(word));
        rank(word, &mut found);
        found.truncate(OFFERED);
        found
    }
}

/// The word with a letter doubled, or one of two the same taken out, wherever that can be.
fn doubled(word: &str) -> Vec<String> {
    let letters: Vec<char> = word.chars().collect();
    let mut all = Vec::with_capacity(letters.len());
    for (at, letter) in letters.iter().enumerate() {
        let mut other = letters.clone();
        if letters.get(at + 1) == Some(letter) {
            other.remove(at);
        } else {
            other.insert(at, *letter);
        }
        all.push(other.into_iter().collect());
    }
    all
}

/// How many letters are to be put in, taken out, changed, or swapped with the one beside them.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut table = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (row, cells) in table.iter_mut().enumerate() {
        cells[0] = row;
    }
    table[0] = (0..=b.len()).collect();
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let changed = table[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut least = changed.min(table[i - 1][j] + 1).min(table[i][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(table[i - 2][j - 2] + 1);
            }
            table[i][j] = least;
        }
    }
    table[a.len()][b.len()]
}

/// The fewest changes first, then those of the same letters, then those as long (`rankSuggestions.js`).
fn rank(word: &str, found: &mut [String]) {
    let letters = |word: &str| word.to_lowercase().chars().collect::<Vec<_>>();
    let sorted = |mut letters: Vec<char>| {
        letters.sort_unstable();
        letters
    };
    let own = letters(word);
    let (same, long) = (sorted(own.clone()), word.chars().count());
    found.sort_by_cached_key(|one| {
        let its = letters(one);
        let distance = distance(&own, &its);
        (distance, sorted(its) != same, one.chars().count() != long)
    });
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

/// The word that `at` is in or beside.
pub fn word_beside(line: &str, at: usize) -> Option<Range<usize>> {
    words(line).into_iter().find(|word| word.start <= at && at <= word.end)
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
    /// anything changed. Without anything that says what `is_right` nothing is underlined.
    pub fn check<'a>(
        &mut self,
        lines: impl Iterator<Item = &'a Line>,
        cursor: Option<usize>,
        is_right: Option<&dyn Fn(&str) -> bool>,
    ) -> bool {
        let mut marks = Vec::new();
        if let Some(is_right) = is_right {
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
                        if !is_code && !is_right(word) && !is_typed() {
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
        let is_right = |word: &str| speller.is_right(word);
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
            misspelled.check(preview(text).iter(), cursor, Some(&is_right));
            assert_eq!(shown(&misspelled), after, "{text:?} after");
        }
        // Turned off.
        misspelled.follow("teh");
        assert!(misspelled.check(preview("teh").iter(), None, Some(&is_right)));
        assert!(misspelled.check(preview("teh").iter(), None, None));
        assert_eq!(misspelled.ranges().count(), 0);
    }

    #[test]
    fn corrections_come_as_today() {
        let vectors: Value = serde_json::from_str(VECTORS).unwrap();
        let words = |of: &Value| -> Vec<String> {
            of.as_array().unwrap().iter().map(|it| it.as_str().unwrap().to_owned()).collect()
        };
        for case in vectors["ranked"].as_array().unwrap() {
            let mut found = words(&case[1]);
            rank(case[0].as_str().unwrap(), &mut found);
            assert_eq!(found, words(&case[2]), "{}", case[0]);
        }
        // Which ones there are is another checker's: what was meant is among them, at least wherever it is in today's.
        let speller = Speller::new(Language::British);
        let mut missing = Vec::new();
        for case in vectors["offered"].as_array().unwrap() {
            let (word, meant) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
            let (ours, todays) = (speller.corrections(word), words(&case[2]));
            assert!(ours.len() <= OFFERED);
            let has = |all: &[String]| all.iter().any(|one| one == meant);
            if !has(&ours) {
                missing.push((word, has(&todays), ours));
            }
        }
        assert!(missing.iter().all(|(_, is_in_todays, _)| !is_in_todays), "{missing:#?}");
        assert!(missing.len() <= 3, "{missing:#?}");
    }

    #[test]
    fn the_language_is_the_systems_unless_its_chosen() {
        let auto = |tags: &[&str]| Choice::default().resolve(tags.iter().copied());
        assert_eq!(auto(&["ru-RU", "en-US"]), Some(Language::American));
        assert_eq!(auto(&["en_AU.UTF-8"]), Some(Language::British));
        assert_eq!(auto(&["en"]), Some(Language::British));
        assert_eq!(auto(&["ja", "C"]), None);
        let chosen = Choice { language: Some(Language::American), ..Choice::default() };
        assert_eq!(chosen.resolve(["ja"]), Some(Language::American));
        assert_eq!(Choice { is_off: true, ..chosen }.resolve(["en"]), None);
        assert_eq!(word_beside("a wrold b", 7), Some(2..7));
        assert_eq!(word_beside("a @wrold b", 5), None);
    }
}
