//! Group chats: who's in one, the keys of its periods, its messages and calls, its name and picture.
//!
//! Everybody in a group has its key, so what's sent in it is signed as well: a member working with the server
//! couldn't write in another's name.

mod log;
mod name;

pub use log::{Change, Log, LogEntry, MAX_MEMBERS, Record, new_record};
pub use name::{MAX_NAME, Name, NewName, Picture, SignedName, clean_name};

use zeroize::Zeroizing;

use super::account::{EncryptionKey, IdentityKey, verify};
use super::header::{Links, Sent};
use super::key::Key;
use super::previews::{self, Embed};
use super::{Refused, Result, decode_exact, encode, or_empty, reaction, text};

const WRAP_PURPOSE: &str = "voicaw/group-key-wrap/v1";
const SIGNATURE: usize = 64;

/// Which copy of which key: each member gets their own, from who made it.
#[derive(Clone, Copy, Debug)]
pub struct KeyCopy<'a> {
    pub group: &'a str,
    pub epoch: i64,
    /// How long the group's log was.
    pub log_length: i64,
    pub by: i64,
    pub to: i64,
}

impl KeyCopy<'_> {
    fn context(&self) -> String {
        let Self { group, epoch, log_length, by, to } = self;
        format!("voicaw/group-key/v1|{group}|{epoch}|{log_length}|{by}|{to}")
    }

    /// `theirs`: the member's encryption key, checked.
    pub fn wrap(&self, key: &[u8; 32], mine: &EncryptionKey, theirs: &str) -> Result<String> {
        let wrapping = mine.key_with(theirs, WRAP_PURPOSE)?;
        let key = Zeroizing::new(encode(key));
        Ok(wrapping.seal_as("v1.", &self.context(), key.as_bytes()))
    }

    /// `theirs`: the encryption key of who made it, checked.
    pub fn open(&self, mine: &EncryptionKey, theirs: &str, envelope: &str) -> Result<EpochKey> {
        let wrapping = mine.key_with(theirs, WRAP_PURPOSE)?;
        let key = Zeroizing::new(wrapping.open_as("v1.", &self.context(), envelope)?);
        let key = std::str::from_utf8(&key).map_err(|_| Refused)?;
        Ok(EpochKey::new(self.group, self.epoch, &Zeroizing::new(decode_exact(key)?)))
    }
}

/// A group's key for one period: there's a new one whenever who's in it changes.
#[derive(Clone)]
pub struct EpochKey {
    pub(super) key: Key,
    group: String,
    epoch: i64,
}

/// Whether it's from who the server says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    Right,
    Wrong,
    /// From before signing (2026-09-30).
    Missing,
    /// There was no key to check it with.
    Unchecked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub text: String,
    pub signature: Signature,
    /// Nothing in messages from before 2026-11-19.
    pub sent: Option<Sent>,
}

/// What something's encrypted for, and what its signature's for.
struct Contexts {
    encrypted: String,
    signed: String,
}

impl EpochKey {
    pub fn new(group: &str, epoch: i64, key: &[u8; 32]) -> Self {
        Self { key: Key::new(key), group: group.to_owned(), epoch }
    }

    pub fn epoch(&self) -> i64 {
        self.epoch
    }

    fn message(&self, by: i64, links: Links) -> Contexts {
        let Self { group, epoch, .. } = self;
        let (reply, edit) = (or_empty(links.reply_to), or_empty(links.edit_of));
        Contexts {
            encrypted: format!("voicaw/group-msg/v1|{group}|{epoch}|{by}"),
            signed: format!("voicaw/group-msg-sig/v1|{group}|{epoch}|{by}|{reply}|{edit}"),
        }
    }

    fn reaction(&self, message: i64, by: i64) -> Contexts {
        let Self { group, epoch, .. } = self;
        Contexts {
            encrypted: format!("voicaw/group-reaction/v1|{group}|{message}|{by}"),
            signed: format!("voicaw/group-reaction-sig/v1|{group}|{epoch}|{message}|{by}"),
        }
    }

    fn call(&self, call: &str, by: i64) -> Contexts {
        let Self { group, epoch, .. } = self;
        Contexts {
            encrypted: format!("voicaw/group-call-key/v1|{call}|{group}|{epoch}|{by}"),
            signed: format!("voicaw/group-call-key-sig/v1|{call}|{group}|{epoch}|{by}"),
        }
    }

    fn previews(&self, message: i64, by: i64) -> Contexts {
        let Self { group, epoch, .. } = self;
        let of = format!("|{group}|{epoch}|{message}|{by}");
        Contexts {
            encrypted: format!("voicaw/group-link-previews/v1{of}"),
            signed: format!("voicaw/group-link-previews-sig/v1{of}"),
        }
    }

    fn seal(&self, version: &str, of: &Contexts, me: &IdentityKey, bytes: &[u8]) -> String {
        let signed = [&me.sign(&of.signed, bytes)[..], bytes].concat();
        self.key.seal_as(version, &of.encrypted, &signed)
    }

    /// `identity`: whose it's said to be, by the group's checked log.
    fn open(
        &self,
        version: &str,
        of: &Contexts,
        identity: Option<&str>,
        envelope: &str,
    ) -> Result<(Vec<u8>, Signature)> {
        let mut signed = self.key.open_as(version, &of.encrypted, envelope)?;
        if signed.len() < SIGNATURE {
            return Err(Refused);
        }
        let bytes = signed.split_off(SIGNATURE);
        let signature = match identity {
            None => Signature::Unchecked,
            Some(identity) if verify(identity, &of.signed, &bytes, &signed) => Signature::Right,
            Some(_) => Signature::Wrong,
        };
        Ok((bytes, signature))
    }

    /// A message, or an edit of one. `now` in seconds.
    pub fn seal_message(
        &self,
        by: i64,
        me: &IdentityKey,
        message: &str,
        links: Links,
        now: i64,
    ) -> String {
        let mut of = self.message(by, links);
        of.encrypted.push_str("|v3");
        self.seal("v3.", &of, me, Sent::new(links, now).with(message).as_bytes())
    }

    /// `links`: what the server says of it.
    pub fn open_message(
        &self,
        by: i64,
        links: Links,
        identity: Option<&str>,
        envelope: &str,
    ) -> Result<Opened> {
        let mut of = self.message(by, links);
        if envelope.starts_with("v3.") {
            of.encrypted.push_str("|v3");
            let (bytes, signature) = self.open("v3.", &of, identity, envelope)?;
            let (text, sent) = Sent::split(text(bytes))?;
            return Ok(Opened { text, signature, sent: Some(sent) });
        }
        let (bytes, signature) = self.open_older(&of, identity, envelope)?;
        Ok(Opened { text: text(bytes), signature, sent: None })
    }

    fn open_older(
        &self,
        of: &Contexts,
        identity: Option<&str>,
        envelope: &str,
    ) -> Result<(Vec<u8>, Signature)> {
        if envelope.starts_with("v2.") {
            return self.open("v2.", of, identity, envelope);
        }
        Ok((self.key.open_as("v1.", &of.encrypted, envelope)?, Signature::Missing))
    }

    pub fn seal_reaction(
        &self,
        message: i64,
        by: i64,
        me: &IdentityKey,
        emoji: &str,
    ) -> Result<String> {
        Ok(self.seal("v2.", &self.reaction(message, by), me, &reaction::padded(emoji)?))
    }

    pub fn open_reaction(
        &self,
        message: i64,
        by: i64,
        identity: Option<&str>,
        envelope: &str,
    ) -> Result<(String, Signature)> {
        let (bytes, signature) =
            self.open_older(&self.reaction(message, by), identity, envelope)?;
        Ok((reaction::unpadded(bytes)?, signature))
    }

    pub fn seal_call_key(&self, call: &str, by: i64, me: &IdentityKey, key: &[u8; 32]) -> String {
        self.seal("v2.", &self.call(call, by), me, key)
    }

    /// Only one that's signed by who starts the call.
    pub fn open_call_key(
        &self,
        call: &str,
        by: i64,
        identity: &str,
        envelope: &str,
    ) -> Result<Zeroizing<[u8; 32]>> {
        let opened = self.open("v2.", &self.call(call, by), Some(identity), envelope)?;
        let (key, Signature::Right) = opened else { return Err(Refused) };
        let key = Zeroizing::new(key);
        key.as_slice().try_into().map(Zeroizing::new).map_err(|_| Refused)
    }

    /// Pictures of a message's links. `content`: the message as it's stored. None if there's nothing to say.
    pub fn seal_previews(
        &self,
        message: i64,
        by: i64,
        me: &IdentityKey,
        content: &str,
        embeds: &[Embed],
    ) -> Option<String> {
        let json = previews::written(embeds, content)?;
        Some(self.seal("v2.", &self.previews(message, by), me, json.as_bytes()))
    }

    /// Only what the message's sender made, for this message. `shown`: its text.
    pub fn open_previews(
        &self,
        message: i64,
        by: i64,
        identity: &str,
        content: &str,
        shown: &str,
        envelope: &str,
    ) -> Vec<Embed> {
        match self.open("v2.", &self.previews(message, by), Some(identity), envelope) {
            Ok((json, Signature::Right)) => previews::read(&text(json), content, shown),
            _ => Vec::new(),
        }
    }
}
