//! The app's text in every language: the React app's files (client/src/i18n, see Translations in
//! docs/client.md), with the parts of i18next they use: `{{names}}`, plurals and simple tags.

use std::{borrow::Cow, fmt::Display};

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    English,
    Russian,
    Japanese,
    Thai,
}

/// A piece of a string with tags: `<b>Sam</b> joined` is "Sam" tagged `b`, then " joined".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub tag: Option<&'static str>,
    pub text: String,
}

/// What to put in a string's `{{names}}`.
pub type Values<'a> = [(&'a str, &'a dyn Display)];

impl Language {
    pub const ALL: [Self; 4] = [Self::English, Self::Russian, Self::Japanese, Self::Thai];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en-GB",
            Self::Russian => "ru",
            Self::Japanese => "ja",
            Self::Thai => "th",
        }
    }

    /// The language's name in itself, for the list to choose from.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English (UK)",
            Self::Russian => "Русский",
            Self::Japanese => "日本語",
            Self::Thai => "ไทย",
        }
    }

    /// The first of the system's languages (`ru-RU`, `en_US.UTF-8`...) that we have, else British
    /// English.
    pub fn from_system<'a>(wanted: impl IntoIterator<Item = &'a str>) -> Self {
        let base = |tag: &str| {
            tag.split(['-', '_', '.'])
                .next()
                .unwrap_or("")
                .to_lowercase()
        };
        wanted
            .into_iter()
            .find_map(|tag| Self::ALL.into_iter().find(|l| base(l.code()) == base(tag)))
            .unwrap_or_default()
    }

    fn strings(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::English => EN_GB,
            Self::Russian => RU,
            Self::Japanese => JA,
            Self::Thai => TH,
        }
    }

    fn find(self, key: &str) -> Option<&'static str> {
        let strings = self.strings();
        strings
            .binary_search_by_key(&key, |(k, _)| k)
            .ok()
            .map(|at| strings[at].1)
    }

    /// Which plural form `count` takes, as `Intl.PluralRules` says.
    fn plural(self, count: u64) -> &'static str {
        match self {
            Self::English if count == 1 => "one",
            Self::Russian => match (count % 10, count % 100) {
                (1, tens) if tens != 11 => "one",
                (2..=4, tens) if !(12..=14).contains(&tens) => "few",
                _ => "many",
            },
            _ => "other",
        }
    }

    fn lookup(self, key: &str, count: Option<u64>) -> Option<&'static str> {
        count
            .and_then(|count| self.find(&format!("{key}_{}", self.plural(count))))
            .or_else(|| self.find(key))
    }

    /// The string as written, in British English if this language doesn't have it. A key nobody
    /// has shows as itself (a test checks that the app's keys exist).
    fn template<'k>(self, key: &'k str, count: Option<u64>) -> Cow<'k, str> {
        self.lookup(key, count)
            .or_else(|| Self::English.lookup(key, count))
            .map_or(Cow::Borrowed(key), Cow::Borrowed)
    }

    pub fn text(self, key: &str, values: &Values) -> String {
        fill(&self.template(key, None), values)
    }

    /// The form of the string for `count`, which also fills `{{count}}`.
    pub fn plural_text(self, key: &str, count: u64, values: &Values) -> String {
        let mut all = values.to_vec();
        all.push(("count", &count));
        fill(&self.template(key, Some(count)), &all)
    }

    /// A string with tags, in pieces, in the form for `count` if there is one. An empty tag
    /// (`<names></names>`) is a place for the caller to put something. Tags are only read from
    /// our own text, before the values go in: somebody called `<b>` stays `<b>`.
    pub fn pieces(self, key: &str, count: Option<u64>, values: &Values) -> Vec<Piece> {
        let mut values = values.to_vec();
        if let Some(count) = &count {
            values.push(("count", count));
        }
        let found = self
            .lookup(key, count)
            .or_else(|| Self::English.lookup(key, count));
        let Some(mut rest) = found else {
            return vec![Piece {
                tag: None,
                text: key.to_owned(),
            }];
        };
        let mut pieces = Vec::new();
        let mut push = |tag: Option<&'static str>, text: &str| {
            if tag.is_some() || !text.is_empty() {
                pieces.push(Piece {
                    tag,
                    text: fill(text, &values),
                });
            }
        };
        while let Some((before, tag, inside, after)) = next_tag(rest) {
            push(None, before);
            push(Some(tag), inside);
            rest = after;
        }
        push(None, rest);
        pieces
    }
}

/// The first `<tag>inside</tag>` of a string, with what's before and after it.
fn next_tag(
    text: &'static str,
) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    text.match_indices('<').find_map(|(open, _)| {
        let (tag, rest) = text[open + 1..].split_once('>')?;
        if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let (inside, after) = rest.split_once(&format!("</{tag}>"))?;
        Some((&text[..open], tag, inside, after))
    })
}

/// Puts the values in a string's `{{names}}`, once: a value holding `{{...}}` stays as it is.
/// A name without a value stays visible, as i18next leaves it.
fn fill(template: &str, values: &Values) -> String {
    let mut filled = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some((before, after)) = rest.split_once("{{") {
        let Some((name, after)) = after.split_once("}}") else {
            break;
        };
        filled.push_str(before);
        match values.iter().find(|(n, _)| *n == name.trim()) {
            Some((_, value)) => filled.push_str(&value.to_string()),
            None => filled.push_str(&format!("{{{{{name}}}}}")),
        }
        rest = after;
    }
    filled.push_str(rest);
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by vectors/i18n.mjs with JavaScript's own plural rules and i18next.
    const VECTORS: &str = include_str!("../../vectors/data/i18n.json");

    #[test]
    fn says_what_i18next_says() {
        let vectors: serde_json::Value = serde_json::from_str(VECTORS).unwrap();
        for language in Language::ALL {
            let expected = &vectors[language.code()];
            for case in expected["plurals"].as_array().unwrap() {
                let count = case[0].as_u64().unwrap();
                assert_eq!(
                    language.plural(count),
                    case[1],
                    "{} {count}",
                    language.code()
                );
            }
            for case in expected["texts"].as_array().unwrap() {
                let key = case["key"].as_str().unwrap();
                let name = case["name"].as_str().unwrap();
                let text = match case["count"].as_u64() {
                    Some(count) => language.plural_text(key, count, &[("name", &name)]),
                    None => language.text(key, &[("name", &name)]),
                };
                assert_eq!(text, case["text"], "{} {key}", language.code());
            }
        }
    }

    #[test]
    fn strings_are_sorted_and_read_whole() {
        for language in Language::ALL {
            let strings = language.strings();
            assert!(strings.len() > 1000, "{}", language.code());
            assert!(
                strings.windows(2).all(|pair| pair[0].0 < pair[1].0),
                "{}",
                language.code()
            );
        }
    }

    #[test]
    fn follows_the_system() {
        assert_eq!(
            Language::from_system(["fr-FR", "ru_RU.UTF-8", "ja"]),
            Language::Russian
        );
        assert_eq!(Language::from_system(["en-US"]), Language::English);
        assert_eq!(Language::from_system(["C", ""]), Language::English);
        assert_eq!(Language::from_system([]), Language::English);
    }

    #[test]
    fn values_are_never_read_as_our_text() {
        let name = "{{name}}<b>x</b>";
        assert_eq!(
            fill("{{ name }} and {{nobody}}!", &[("name", &name)]),
            format!("{name} and {{{{nobody}}}}!")
        );
        assert_eq!(fill("odd {{name", &[("name", &name)]), "odd {{name");
        for language in Language::ALL {
            for (key, text) in language
                .strings()
                .iter()
                .filter(|(_, text)| text.contains("</"))
            {
                let pieces = language.pieces(key, None, &[]);
                let tagged = pieces.iter().filter(|piece| piece.tag.is_some()).count();
                assert_eq!(
                    tagged,
                    text.matches("</").count(),
                    "{} {key}",
                    language.code()
                );
            }
        }
        assert_eq!(next_tag("a < b, 1 <2> 3"), None);
        let key = "chat.reactions.cardOthers";
        let pieces = Language::English.pieces(key, Some(2), &[("emoji", &name)]);
        assert_eq!(
            pieces[0],
            Piece {
                tag: Some("emoji"),
                text: name.to_owned()
            }
        );
        assert_eq!(
            pieces[2],
            Piece {
                tag: Some("names"),
                text: String::new()
            }
        );
        assert_eq!(pieces[3].text, " and 2 others");
    }

    #[test]
    fn a_missing_key_shows_as_itself() {
        assert_eq!(Language::Thai.text("no.such.key", &[]), "no.such.key");
    }
}
