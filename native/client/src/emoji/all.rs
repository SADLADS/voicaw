//! All emoji there are pictures of, as the picker has them (`emoji/emojiIndex.js`), and those of guilds as they're written
//! in messages (`emoji/customEmoji.js`).

use std::sync::LazyLock;

use regex::Regex;

use super::{ACTIVITY, DRAWN, FLAGS, FOODS, NATURE, OBJECTS, PEOPLE, PLACES, SYMBOLS, look_up};

#[derive(Debug, PartialEq, Eq)]
pub struct Emoji {
    pub id: &'static str,
    pub name: &'static str,
    /// Its name in small letters.
    pub(super) small: &'static str,
    pub(super) keywords: &'static [&'static str],
    /// What it's written as between colons: its id, and others.
    pub codes: &'static [&'static str],
    /// The character itself, in each skin tone if it has any.
    pub(super) looks: &'static [&'static str],
    /// Which goes first of what's found as well.
    pub(super) place: u16,
}

/// In the picker's order, each with the key of what it's called.
pub static KINDS: [(&str, &[Emoji]); 8] = [
    ("chat.emojiPicker.categories.people", &PEOPLE),
    ("chat.emojiPicker.categories.nature", &NATURE),
    ("chat.emojiPicker.categories.foods", &FOODS),
    ("chat.emojiPicker.categories.activity", &ACTIVITY),
    ("chat.emojiPicker.categories.places", &PLACES),
    ("chat.emojiPicker.categories.objects", &OBJECTS),
    ("chat.emojiPicker.categories.symbols", &SYMBOLS),
    ("chat.emojiPicker.categories.flags", &FLAGS),
];

fn all() -> impl Iterator<Item = &'static Emoji> {
    KINDS.iter().flat_map(|(_, all)| *all)
}

impl Emoji {
    /// `tone`: 0 is yellow, 1 to 5 light to dark. Most have only one.
    pub fn in_tone(&self, tone: u8) -> &'static str {
        let tone = if self.looks.len() == 6 { usize::from(tone) } else { 0 };
        self.looks.get(tone).unwrap_or(&self.looks[0])
    }

    /// The lower the better. `code`: what's wanted as one would be written.
    fn rank(&self, wanted: &str, code: &str) -> Option<u8> {
        let of_code = |one: &&str| match one.find(code) {
            Some(0) if one.len() == code.len() => Some(0),
            Some(0) => Some(1),
            Some(_) => Some(3),
            None => None,
        };
        let rank = self.codes.iter().filter_map(of_code).min();
        if rank.is_none_or(|rank| rank > 2) {
            let mut places = self.small.match_indices(wanted);
            if places.any(|(at, _)| at == 0 || self.small[..at].ends_with(' ')) {
                return Some(2);
            }
        }
        rank.or_else(|| {
            let begins = |word: &str| {
                let codes = self.codes.iter().flat_map(|code| code.split('_'));
                let mut known =
                    self.small.split_whitespace().chain(self.keywords.iter().copied()).chain(codes);
                known.any(|one| one.starts_with(word))
            };
            wanted.split_whitespace().all(begins).then_some(4)
        })
    }
}

/// By any of its characters.
pub fn find(character: &str) -> Option<&'static Emoji> {
    by_id(look_up(&DRAWN, character)?)
}

pub fn by_id(id: &str) -> Option<&'static Emoji> {
    static BY_ID: LazyLock<Vec<&Emoji>> = LazyLock::new(|| {
        let mut all: Vec<_> = all().collect();
        all.sort_unstable_by_key(|one| one.id);
        all
    });
    Some(BY_ID[BY_ID.binary_search_by_key(&id, |one| one.id).ok()?])
}

/// The best first.
pub fn search(wanted: &str, most: usize) -> Vec<&'static Emoji> {
    let wanted = wanted.to_lowercase();
    let wanted = wanted.strip_prefix(':').unwrap_or(&wanted);
    let wanted = wanted.strip_suffix(':').unwrap_or(wanted).trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    // "heart eyes" is `heart_eyes`, too.
    let code = wanted.split_whitespace().collect::<Vec<_>>().join("_");
    let mut found: Vec<_> = all().filter_map(|one| Some((one.rank(wanted, &code)?, one))).collect();
    found.sort_unstable_by_key(|(rank, one)| (*rank, one.id.len(), one.place));
    found.into_iter().take(most).map(|(_, one)| one).collect()
}

/// The name and the id of one that somebody added, if that's all there is.
pub fn custom(text: &str) -> Option<(&str, &str)> {
    static CUSTOM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^<:([A-Za-z0-9_]{2,32}):([0-9]+)>$").expect("a pattern"));
    let found = CUSTOM.captures(text)?;
    Some((found.get(1)?.as_str(), found.get(2)?.as_str()))
}

/// What a reaction is called, between colons. None for what isn't an emoji.
pub fn code_of(reaction: &str) -> Option<&str> {
    custom(reaction).map(|(name, _)| name).or_else(|| Some(find(reaction)?.id))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn finds_what_todays_app_does() {
        let cases: Value =
            serde_json::from_str(include_str!("../../../vectors/data/emoji.json")).unwrap();
        for (wanted, expected) in cases["searches"].as_object().unwrap() {
            let found: Vec<_> = search(wanted, 50).iter().map(|one| one.id).collect();
            assert_eq!(json!(found), *expected, "{wanted}");
        }
        for (text, expected) in cases["codes"].as_object().unwrap() {
            assert_eq!(json!(code_of(text)), *expected, "{text}");
        }
        let kinds = KINDS.map(|(_, all)| all.iter().map(|one| one.id).collect::<Vec<_>>());
        assert_eq!(json!(kinds), cases["kinds"]);
    }

    #[test]
    fn has_skin_tones() {
        let wave = find("👋🏽").unwrap();
        assert_eq!((wave.in_tone(2), wave.in_tone(0), wave.in_tone(9)), ("👋🏼", "👋", "👋"));
        assert_eq!(find("🔥").unwrap().in_tone(3), "🔥");
        assert!(find("a").is_none() && custom("<:a:1>").is_none());
        assert_eq!(custom("<:blob:56>"), Some(("blob", "56")));
    }
}
