//! A message, once it's opened.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::changes::Members;
use super::files::Attached;
use super::kept::Found;
use super::plain::{Plain, Webhook};
use super::reader::Sealed;
use crate::encryption::Embed;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
pub enum Id {
    Stored(i64),
    /// It's on its way: by what the server will know its retries by.
    Sending(Arc<str>),
    /// It couldn't be sent: by the same.
    Unsent(Arc<str>),
    /// Somebody came or left, not a message: which in the group's log.
    Change(usize),
    /// A bot's, to them alone: only this app has it.
    Private(i64),
}

/// The server's numbers for those a bot wrote to one person start here.
const PRIVATE: i64 = 1 << 52;

impl Id {
    pub fn stored(&self) -> Option<i64> {
        if let Self::Stored(id) = self { Some(*id) } else { None }
    }

    /// Of a channel's message.
    pub(super) fn in_channel(id: i64) -> Self {
        if id >= PRIVATE { Self::Private(id) } else { Self::Stored(id) }
    }

    /// What the server knows it by, stored or not.
    pub fn number(&self) -> Option<i64> {
        if let Self::Private(id) = self { Some(*id) } else { self.stored() }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum Body {
    Text(Arc<str>),
    /// It doesn't open.
    Unreadable,
    /// It's signed, but not by who the server says it's from: it isn't shown.
    Forged,
    /// A poll has ended: its text, if that's its author's, when it was sent, and its votes.
    PollEnded {
        poll: Option<Arc<str>>,
        #[serde(default)]
        sent_at: Option<i64>,
        votes: Vec<Reaction>,
    },
    /// The group's name was changed: to what, if that's signed by who's said to have done it.
    Renamed(Option<Arc<str>>),
    /// The group has another picture, or none any more.
    NewPicture {
        is_there: bool,
    },
    /// A call, as the server tells of it.
    Call(Arc<str>),
    /// Somebody pinned the message this one names.
    Pinned,
    Members(Members),
    /// Somebody started a thread by itself: what it was called then.
    Thread(Arc<str>),
    /// Something the server tells of that's newer than this app: nothing's shown.
    Unknown,
}

impl Body {
    pub fn text(&self) -> Option<&Arc<str>> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Message {
    pub id: Id,
    /// Stays the same from when it's sent until it's stored, so that it stays the same one on screen.
    pub nonce: Option<Arc<str>>,
    pub by: i64,
    pub by_name: Arc<str>,
    /// In seconds.
    pub at: i64,
    pub body: Body,
    /// Which other one it answers, or is about.
    pub parent: Option<Parent>,
    pub is_edited: bool,
    pub edited_at: Option<i64>,
    pub pin: Option<Pin>,
    pub reactions: Vec<Reaction>,
    pub embeds: Vec<Embed>,
    /// What else is in it where the server reads along. None in an encrypted chat, whatever it says there. Such chats aren't
    /// in the copies on this device.
    #[serde(skip)]
    pub plain: Option<Arc<Plain>>,
    /// What its sender says of it doesn't fit what the server does: shown with a warning.
    pub is_misplaced: bool,
    /// From before messages in groups were signed.
    pub is_unsigned: bool,
    /// Its sender's own id: two with the same are one that was delivered twice.
    pub sent_id: Option<Arc<str>>,
    /// Those its text only has the numbers of, until it's sent.
    #[serde(skip)]
    pub files: Arc<[Attached]>,
    /// As the server has it, which its previews and edits are bound to. Not in the copies on this device.
    #[serde(skip, default = "nothing")]
    pub(super) content: Arc<str>,
    /// Which of the group's keys opens it.
    pub(super) epoch: Option<i64>,
}

impl Message {
    /// One that was found in a search, with only what it says.
    pub fn found(found: &Found) -> Self {
        let Found { id, by, at, .. } = *found;
        let body = Body::Text(found.text.clone());
        Self { is_unsigned: found.is_unsigned, ..Self::notice(Id::Stored(id), by, at, body) }
    }

    /// Something that's told of between the messages.
    pub(super) fn notice(id: Id, by: i64, at: i64, body: Body) -> Self {
        Self {
            id,
            nonce: None,
            by,
            by_name: nothing(),
            at,
            body,
            parent: None,
            is_edited: false,
            edited_at: None,
            pin: None,
            reactions: Vec::new(),
            embeds: Vec::new(),
            plain: None,
            is_misplaced: false,
            is_unsigned: false,
            sent_id: None,
            files: Arc::default(),
            content: nothing(),
            epoch: None,
        }
    }
}

fn nothing() -> Arc<str> {
    "".into()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Parent {
    pub id: i64,
    pub by: Option<i64>,
    pub by_name: Option<Arc<str>>,
    /// None if it's been deleted, or isn't a message with a text.
    pub body: Option<Body>,
    /// What it is, if it isn't a message.
    pub system: Option<Arc<str>>,
    /// Which webhook it's from, if it's one's.
    #[serde(skip)]
    pub webhook: Option<Webhook>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Pin {
    pub at: i64,
    pub by: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Reaction {
    pub id: i64,
    pub by: i64,
    pub emoji: Arc<str>,
    pub at: Option<i64>,
}

/// As the server sends one, of a group or not.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Row {
    pub id: i64,
    pub sender_id: i64,
    pub recipient_id: Option<i64>,
    pub epoch: Option<i64>,
    pub content: Option<String>,
    pub timestamp: i64,
    pub parent_message_id: Option<i64>,
    pub edited: Option<i64>,
    pub edited_at: Option<i64>,
    pub pinned_at: Option<i64>,
    pub pinned_by: Option<i64>,
    pub system: Option<String>,
    pub link_previews: Option<String>,
    pub sender_username: String,
    pub sender_display_name: Option<String>,
    pub parent_content: Option<String>,
    pub parent_epoch: Option<i64>,
    pub parent_system: Option<String>,
    pub parent_timestamp: Option<i64>,
    pub parent_reply_to: Option<i64>,
    pub parent_edited: Option<i64>,
    pub parent_sender_id: Option<i64>,
    pub parent_username: Option<String>,
    pub parent_webhook_id: Option<i64>,
    pub parent_webhook_avatar: Option<String>,
    pub parent_import_id: Option<i64>,
    pub reactions: Vec<ReactionRow>,
    pub poll_reactions: Vec<ReactionRow>,
    /// Where the server reads along.
    pub embeds: Value,
    pub attachments: Value,
    pub flags: i64,
    pub link_embeds: Value,
    pub webhook_id: Option<i64>,
    pub webhook_avatar: Option<String>,
    pub sender_bot: Option<i64>,
    pub mention_everyone: Value,
    pub mention_roles: Value,
    pub hidden_voters: Option<usize>,
    pub components: Value,
    pub interaction: Value,
    pub thread: Value,
}

impl Row {
    pub fn sealed(&self) -> Sealed<'_> {
        Sealed {
            content: self.content.as_deref().unwrap_or_default(),
            id: self.id,
            by: self.sender_id,
            epoch: self.epoch,
            reply_to: self.parent_message_id,
            is_edited: self.edited.unwrap_or(0) != 0,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct ReactionRow {
    pub id: i64,
    #[serde(default)]
    pub message_id: i64,
    pub user_id: i64,
    /// Encrypted, or the emoji itself.
    #[serde(alias = "emoji")]
    pub content: String,
    pub timestamp: Option<i64>,
}
