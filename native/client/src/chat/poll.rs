//! A poll, as it's written in a message's text (`client/src/utils/pollMarkup.js`).

use serde::Deserialize;
use serde_json::Value;

use crate::editor::from_utf16;
use crate::editor::words::is_space;

const START: &str = "poll:v1:";
const MOST_OPTIONS: usize = 20;
/// In UTF-16.
const LONGEST_QUESTION: usize = 300;
const LONGEST_OPTION: usize = 110;
const LONGEST_EMOJI: usize = 64;
const LONGEST: i64 = 14 * 86400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poll {
    pub question: String,
    /// More than one can be chosen.
    pub is_multiple: bool,
    /// Anybody can add answers, to this round of it: another question starts another one.
    pub round: Option<String>,
    /// Who chose what isn't shown until it's over.
    pub is_hidden: bool,
    /// How long it goes on, in seconds.
    pub lasts: Option<i64>,
    /// When whoever made it ended it early.
    pub ended_at: Option<i64>,
    pub options: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub text: String,
    pub emoji: Option<String>,
}

#[derive(Deserialize)]
struct Written {
    q: String,
    o: Vec<Value>,
    #[serde(default)]
    multi: Value,
    #[serde(default)]
    open: Value,
    #[serde(default)]
    r: Value,
    #[serde(default)]
    h: Value,
    #[serde(default)]
    d: Value,
    #[serde(default)]
    x: Value,
}

fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

fn first(text: &str, units: usize) -> String {
    text[..from_utf16(text, units)].to_owned()
}

fn id(value: &Value) -> Option<String> {
    let is_plain = |id: &&str| {
        id.len() == 8 && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    value.as_str().filter(is_plain).map(str::to_owned)
}

/// Whole and more than nothing, also if it's written as 5.0.
fn seconds(value: &Value) -> Option<i64> {
    #[expect(clippy::cast_possible_truncation, reason = "it's whole, and too large is as good")]
    let whole = |number: f64| (number.fract() == 0.).then_some(number as i64);
    value.as_i64().or_else(|| value.as_f64().and_then(whole)).filter(|seconds| *seconds > 0)
}

fn choice(value: &Value) -> Option<Choice> {
    let text = value["t"].as_str().filter(|text| !is_blank(text))?;
    let is_emoji = |emoji: &&str| {
        let length = emoji.encode_utf16().count();
        (1..=LONGEST_EMOJI).contains(&length) && !emoji.contains(is_space)
    };
    Some(Choice {
        id: id(&value["id"])?,
        text: first(text, LONGEST_OPTION),
        emoji: value["e"].as_str().filter(is_emoji).map(str::to_owned),
    })
}

impl Poll {
    /// None if it's any other text, or a poll that isn't written as it should be.
    pub fn read(text: &str) -> Option<Self> {
        let written: Written = serde_json::from_str(text.strip_prefix(START)?).ok()?;
        let mut options: Vec<Choice> = Vec::new();
        for value in written.o.iter().take(MOST_OPTIONS) {
            let option = choice(value)?;
            if options.iter().any(|one| one.id == option.id) {
                return None;
            }
            options.push(option);
        }
        if options.is_empty() || is_blank(&written.q) {
            return None;
        }
        Some(Self {
            question: first(&written.q, LONGEST_QUESTION),
            is_multiple: written.multi == true,
            round: id(&written.r).filter(|_| written.open == true),
            is_hidden: written.h == true,
            lasts: seconds(&written.d).filter(|lasts| *lasts <= LONGEST),
            ended_at: seconds(&written.x),
            options,
        })
    }
}
