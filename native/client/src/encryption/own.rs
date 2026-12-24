//! What only its owner reads: the words they taught the spellchecker, and which emoji they use.

use std::collections::BTreeMap;

use super::account::EncryptionKey;
use super::json::{Fields, Value, parse, quoted, whole};
use super::key::Key;
use super::{Refused, Result, text};

/// What keys for oneself are for. The first kind comes from one's encryption key, the second (not used yet) from
/// one's post-quantum secrets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnPurpose {
    Notes,
    Words,
    Emoji,
}

impl OwnPurpose {
    fn first_version(self) -> &'static str {
        match self {
            Self::Notes => "voicaw/notes-key/v1",
            Self::Words => "voicaw/dictionary-key/v1",
            Self::Emoji => "voicaw/emoji-usage-key/v1",
        }
    }

    pub(super) fn second_version(self) -> &'static str {
        match self {
            Self::Notes => "voicaw/notes-key/v2",
            Self::Words => "voicaw/dictionary-key/v2",
            Self::Emoji => "voicaw/emoji-usage-key/v2",
        }
    }

    pub(super) fn key(self, mine: &EncryptionKey) -> Result<Key> {
        mine.key_with(&mine.public(), self.first_version())
    }
}

/// Its length only says about how many words there are.
const WORDS_STEP: usize = 1024;
const WORDS_MOST: usize = 48 * 1024;
/// Always this long, so it says nothing about how many there are.
const EMOJI_LENGTH: usize = 8 * 1024;
const REACTIONS_KEPT: usize = 64;

pub struct OwnKeys {
    words: Key,
    emoji: Key,
    user: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmojiUsage {
    /// How often each was used, by its id.
    pub counts: BTreeMap<String, i64>,
    pub reactions: BTreeMap<String, i64>,
    /// 0 to 5, if one was chosen.
    pub tone: Option<u8>,
}

fn spaced(mut json: String, length: usize) -> String {
    json.extend(std::iter::repeat_n(' ', length.saturating_sub(json.len())));
    json
}

impl OwnKeys {
    pub fn new(mine: &EncryptionKey, user: i64) -> Result<Self> {
        Ok(Self { words: OwnPurpose::Words.key(mine)?, emoji: OwnPurpose::Emoji.key(mine)?, user })
    }

    /// None if there are too many.
    pub fn seal_words(&self, words: &[String]) -> Option<String> {
        let words: Vec<String> = words.iter().map(|word| quoted(word)).collect();
        let json = format!(r#"{{"v":1,"words":[{}]}}"#, words.join(","));
        let length = json.len().next_multiple_of(WORDS_STEP);
        let json = (json.len() <= WORDS_MOST).then(|| spaced(json, length))?;
        let context = format!("voicaw/dictionary/v1|{}", self.user);
        Some(self.words.seal_as("v1.", &context, json.as_bytes()))
    }

    pub fn open_words(&self, envelope: &str) -> Result<Vec<String>> {
        let context = format!("voicaw/dictionary/v1|{}", self.user);
        let json = text(self.words.open_as("v1.", &context, envelope)?);
        let json = parse(&json).ok_or(Refused)?;
        match (json.whole("v")?, json.get("words")) {
            (1, Some(Value::Array(words))) => {
                Ok(words.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            }
            _ => Err(Refused),
        }
    }

    /// Those used least are left out if there are more than fit.
    pub fn seal_emoji(&self, usage: &EmojiUsage) -> String {
        let most_used = |counts: &BTreeMap<String, i64>| {
            let mut counts: Vec<_> = counts.iter().map(|(id, uses)| (*uses, quoted(id))).collect();
            // Stable: the same order every time.
            counts.sort_by_key(|(uses, _)| std::cmp::Reverse(*uses));
            counts.into_iter().map(|(uses, id)| format!("{id}:{uses}")).collect::<Vec<_>>()
        };
        let (mut counts, mut reactions) = (most_used(&usage.counts), most_used(&usage.reactions));
        reactions.truncate(REACTIONS_KEPT);
        let reactions = reactions.join(",");
        let tone = usage.tone.map_or_else(String::new, |tone| format!(r#","tone":{tone}"#));
        let around = r#"{"v":1,"counts":{},"reactions":{}}"#.len() + reactions.len() + tone.len();
        let mut length = around;
        let fits = counts.iter().take_while(|count| {
            length += count.len() + 1;
            length <= EMOJI_LENGTH
        });
        let fits = fits.count();
        counts.truncate(fits);
        let counts = counts.join(",");
        let json = format!(r#"{{"v":1,"counts":{{{counts}}},"reactions":{{{reactions}}}{tone}}}"#);
        let context = format!("voicaw/emoji-usage/v1|{}", self.user);
        self.emoji.seal_as("v1.", &context, spaced(json, EMOJI_LENGTH).as_bytes())
    }

    pub fn open_emoji(&self, envelope: &str) -> Result<EmojiUsage> {
        let context = format!("voicaw/emoji-usage/v1|{}", self.user);
        let json = text(self.emoji.open_as("v1.", &context, envelope)?);
        let json = parse(&json).ok_or(Refused)?;
        let counts = |of: Option<&Value>| match of {
            Some(Value::Object(counts)) => {
                let counts =
                    counts.iter().filter_map(|(id, uses)| Some((id.to_string(), whole(uses)?)));
                counts.filter(|(_, uses)| *uses > 0).collect()
            }
            _ => BTreeMap::new(),
        };
        let used = json
            .get("counts")
            .filter(|counts| matches!(counts, Value::Object(_) | Value::Array(_)));
        if json.whole("v")? != 1 || used.is_none() {
            return Err(Refused);
        }
        let tone = json.whole("tone").ok().and_then(|tone| u8::try_from(tone).ok());
        Ok(EmojiUsage {
            counts: counts(used),
            reactions: counts(json.get("reactions")),
            tone: tone.filter(|tone| *tone <= 5),
        })
    }
}
