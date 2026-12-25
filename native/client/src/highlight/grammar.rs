//! highlight.js's grammars, as assets/highlight.mjs wrote them.

use std::collections::HashMap;
use std::sync::OnceLock;

use regress::Regex;
use serde::Deserialize;

const TABLE: &str = include_str!("../../../assets/highlight.txt");

/// A mode, a regular expression or a list of keywords, by its number in its language.
pub type Number = usize;

#[derive(Deserialize)]
pub struct Language {
    pub any_case: bool,
    unicode: bool,
    /// It's never guessed.
    pub no_auto: bool,
    pub superset: Option<String>,
    regexes: Vec<String>,
    /// Each word, what it is, and how much it says about the language.
    pub keywords: Vec<Keywords>,
    /// The first is the language's own.
    pub modes: Vec<Mode>,
    /// Made when they're first asked for: most code only needs a few.
    #[serde(skip)]
    made: Vec<OnceLock<Option<Regex>>>,
}

#[derive(Deserialize)]
#[serde(from = "Vec<(String, String, f64)>")]
pub struct Keywords(HashMap<String, (String, f64)>);

impl From<Vec<(String, String, f64)>> for Keywords {
    fn from(list: Vec<(String, String, f64)>) -> Self {
        Self(list.into_iter().map(|(word, kind, score)| (word, (kind, score))).collect())
    }
}

impl Keywords {
    pub fn get(&self, word: &str) -> Option<(&str, f64)> {
        self.0.get(word).map(|(kind, score)| (kind.as_str(), *score))
    }
}

/// What a rule's own text is.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Scopes {
    Whole(String),
    /// Of its groups. An empty one is as any text there.
    Groups(Vec<(usize, String)>),
}

/// What a grammar does in code of its own.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Callback {
    /// Remembers what it began with.
    Keep,
    /// Only ends with that again.
    Kept,
    /// Only at the text's start.
    Start,
    /// Only if it's a tag, not a type's `<`.
    Tag,
    /// Not after a dot.
    Dot,
}

/// As highlight.js has it.
#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Mode {
    pub scope: Option<String>,
    pub begin: Option<Scopes>,
    pub end: Option<Scopes>,
    /// What each mode in it begins with.
    pub rules: Vec<(Number, Number)>,
    /// Where it, or one it's in, may end.
    pub stop: Option<Number>,
    pub illegal: Option<Number>,
    /// Where it ends itself.
    pub ends: Option<Number>,
    pub words: Option<Number>,
    /// What's looked up as a word.
    pub word: Option<Number>,
    pub starts: Option<Number>,
    /// Other languages in it, and whether it's to be guessed which.
    pub sub: Option<Vec<String>>,
    pub auto: bool,
    pub on: Vec<Callback>,
    pub off: Option<Callback>,
    #[serde(deserialize_with = "score")]
    relevance: Option<f64>,
    pub skip: bool,
    pub exclude_begin: bool,
    pub exclude_end: bool,
    pub return_begin: bool,
    pub return_end: bool,
    pub ends_parent: bool,
    pub ends_with_parent: bool,
}

fn score<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
    f64::deserialize(from).map(Some)
}

impl Mode {
    pub fn relevance(&self) -> f64 {
        self.relevance.unwrap_or(1.)
    }
}

impl Language {
    fn read(json: &str) -> Option<Self> {
        let mut language: Self = serde_json::from_str(json).ok()?;
        language.made = language.regexes.iter().map(|_| OnceLock::new()).collect();
        Some(language)
    }

    pub fn regex(&self, number: Number) -> Option<&Regex> {
        let make = || {
            let case = if self.any_case { "i" } else { "" };
            let unicode = if self.unicode { "u" } else { "" };
            Regex::with_flags(self.regexes.get(number)?, format!("m{case}{unicode}").as_str()).ok()
        };
        self.made.get(number)?.get_or_init(make).as_ref()
    }

    pub fn regexes(&self) -> usize {
        self.regexes.len()
    }
}

struct Entry {
    names: Vec<&'static str>,
    json: &'static str,
    language: OnceLock<Option<Language>>,
}

fn entries() -> &'static [Entry] {
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let entry = |line: &'static str| {
            let (names, json) = line.split_once('\t')?;
            Some(Entry { names: names.split(' ').collect(), json, language: OnceLock::new() })
        };
        TABLE.lines().filter_map(entry).collect()
    })
}

/// By one of its names (`js`). With its own name.
pub fn language(name: &str) -> Option<(&'static str, &'static Language)> {
    let name = name.to_lowercase();
    // One's own name goes before another's short one.
    let own = entries().iter().find(|entry| entry.names.first() == Some(&name.as_str()));
    let entry = own.or_else(|| entries().iter().rfind(|it| it.names.contains(&name.as_str())))?;
    let language = entry.language.get_or_init(|| Language::read(entry.json)).as_ref()?;
    Some((entry.names[0], language))
}
