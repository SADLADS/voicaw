//! Direct messages, and notes, which are messages to oneself.

use super::account::EncryptionKey;
use super::header::{Links, Sent};
use super::key::Key;
use super::own::OwnPurpose;
use super::previews::{self, Embed};
use super::{Refused, Result, decode_exact, encode, reaction, text};

const KEY_PURPOSE: &str = "voicaw/dm-key/v1";

/// What both people of a conversation open its messages with. Ids are people's: who sent it, and to whom. They're
/// part of every message, so the server can't say that one is the other's.
#[derive(Clone)]
pub struct Conversation(Key);

fn message_context(from: i64, to: i64) -> String {
    format!("voicaw/dm/v1|{from}|{to}")
}

fn reaction_context(message: i64, by: i64, (from, to): (i64, i64)) -> String {
    format!("voicaw/dm-reaction/v1|{message}|{by}|{from}|{to}")
}

fn call_context(call: &str, from: i64, to: i64) -> String {
    format!("voicaw/call-key/v1|{call}|{from}|{to}")
}

fn previews_context(message: i64, (from, to): (i64, i64)) -> String {
    format!("voicaw/link-previews/v1|{message}|{from}|{to}")
}

impl Conversation {
    /// `theirs`: the other's encryption key, once it's been checked. Never just as the server gives it.
    pub fn with(mine: &EncryptionKey, theirs: &str) -> Result<Self> {
        mine.key_with(theirs, KEY_PURPOSE).map(Self)
    }

    pub fn notes(mine: &EncryptionKey) -> Result<Self> {
        OwnPurpose::Notes.key(mine).map(Self)
    }

    /// A message, or an edit of one. `now` in seconds.
    pub fn seal(&self, (from, to): (i64, i64), message: &str, links: Links, now: i64) -> String {
        let message = Sent::new(links, now).with(message);
        self.0.seal_as("v2.", &format!("{}|v2", message_context(from, to)), message.as_bytes())
    }

    /// Its text, and what its sender says about it: nothing in messages from before 2026-11-19.
    pub fn open(&self, (from, to): (i64, i64), envelope: &str) -> Result<(String, Option<Sent>)> {
        let context = message_context(from, to);
        if envelope.starts_with("v2.") {
            let message = self.0.open_as("v2.", &format!("{context}|v2"), envelope)?;
            let (message, sent) = Sent::split(text(message))?;
            return Ok((message, Some(sent)));
        }
        Ok((text(self.0.open_as("v1.", &context, envelope)?), None))
    }

    /// `people`: who sent the message, and to whom.
    pub fn seal_reaction(
        &self,
        message: i64,
        by: i64,
        people: (i64, i64),
        emoji: &str,
    ) -> Result<String> {
        let context = reaction_context(message, by, people);
        Ok(self.0.seal_as("v1.", &context, &reaction::padded(emoji)?))
    }

    pub fn open_reaction(
        &self,
        message: i64,
        by: i64,
        people: (i64, i64),
        envelope: &str,
    ) -> Result<String> {
        let context = reaction_context(message, by, people);
        reaction::unpadded(self.0.open_as("v1.", &context, envelope)?)
    }

    /// A call's key, by who starts it.
    pub fn seal_call_key(&self, call: &str, from: i64, to: i64, key: &[u8; 32]) -> String {
        self.0.seal_as("v1.", &call_context(call, from, to), encode(key).as_bytes())
    }

    pub fn open_call_key(
        &self,
        call: &str,
        from: i64,
        to: i64,
        envelope: &str,
    ) -> Result<[u8; 32]> {
        let key = self.0.open_as("v1.", &call_context(call, from, to), envelope)?;
        decode_exact(std::str::from_utf8(&key).map_err(|_| Refused)?)
    }

    /// Pictures of a message's links. `content`: the message as it's stored. None if there's nothing to say.
    pub fn seal_previews(
        &self,
        message: i64,
        people: (i64, i64),
        content: &str,
        embeds: &[Embed],
    ) -> Option<String> {
        let json = previews::written(embeds, content)?;
        Some(self.0.seal_as("v1.", &previews_context(message, people), json.as_bytes()))
    }

    /// None at all if they aren't this message's. `shown`: its text.
    pub fn open_previews(
        &self,
        message: i64,
        people: (i64, i64),
        content: &str,
        shown: &str,
        envelope: &str,
    ) -> Vec<Embed> {
        let json = self.0.open_as("v1.", &previews_context(message, people), envelope);
        json.map_or_else(|_| Vec::new(), |json| previews::read(&text(json), content, shown))
    }
}
