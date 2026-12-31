//! What the server tells of a chat while it's open.

use std::sync::Arc;

use serde_json::Value;

use super::conversation::{Chat, PinRow, With};
use super::message::{Message, ReactionRow, Row};
use super::plain::Update;
use super::reader::Sealed;
use super::timeline::{Change, Edit, Timeline};
use super::{Result, now, read};
use crate::guilds::Thread;

/// Something that's to be opened yet.
pub struct Heard(What);

enum What {
    New(Box<Row>),
    Replaced(Box<Row>),
    Edited {
        message: Arc<Message>,
        content: String,
        /// Besides its text.
        update: Option<Box<Update>>,
    },
    Reacted {
        message: Arc<Message>,
        row: ReactionRow,
    },
    Embeds {
        message: Arc<Message>,
        previews: Option<String>,
    },
    /// Nothing to open.
    Done(Change),
    /// The group has other members, another key or another name.
    Group,
}

impl Chat {
    /// Whether an event is of this chat, and what it says. Quick; [`Chat::open`] is the rest. Each is only heard once the
    /// one before it's been applied: a message may be edited right after it was sent.
    pub fn hear(&self, kind: &str, body: &Value, timeline: &Timeline) -> Option<Heard> {
        let id = |name: &str| body[name].as_i64();
        let found = || timeline.find(id("messageId")?).cloned();
        let kind = match &self.with {
            With::Person { id: with, .. } => {
                if kind == "new_dm" {
                    let row: Row = read(&body["message"])?;
                    let me = self.chats.0.me.id;
                    let people = (row.sender_id, row.recipient_id?);
                    let is_ours = people == (me, *with) || people == (*with, me);
                    return is_ours.then(|| Heard(What::New(Box::new(row))));
                }
                match kind {
                    "edit_dm" => "edit",
                    "delete_dm" => "delete",
                    "dm_pin" => "pin",
                    "dm_link_previews" => "link_previews",
                    // They have the same names.
                    "reaction_add" | "reaction_remove" => kind,
                    _ => return None,
                }
            }
            With::Group { id } => {
                let named = body["groupId"].as_str().or(body["group"]["id"].as_str());
                let kind = kind.strip_prefix("group_dm_").filter(|_| named == Some(id))?;
                match kind {
                    "epoch" | "update" => return Some(Heard(What::Group)),
                    "message_new" => {
                        return Some(Heard(What::New(Box::new(read(&body["message"])?))));
                    }
                    _ => kind.strip_prefix("message_").unwrap_or(kind),
                }
            }
            With::Channel { id: channel } => {
                let kind = kind.strip_prefix("guild_")?;
                if let Some(kind) = kind.strip_prefix("thread_") {
                    return thread_change(kind, body, *channel, timeline);
                }
                let of = id("channelId").or_else(|| body["message"]["channel_id"].as_i64());
                if of != Some(*channel) {
                    return None;
                }
                match kind {
                    "message_new" => {
                        return Some(Heard(What::New(Box::new(read(&body["message"])?))));
                    }
                    "ephemeral_message" => {
                        return Some(Heard(What::New(Box::new(read(&body["message"])?))));
                    }
                    "ephemeral_edit" => {
                        return Some(Heard(What::Replaced(Box::new(read(&body["message"])?))));
                    }
                    "ephemeral_delete" => "delete",
                    "message_embeds" | "poll_voters" => "update",
                    _ => kind.strip_prefix("message_").unwrap_or(kind),
                }
            }
            With::Bot { id: dm } => {
                let kind = kind.strip_prefix("bot_dm_message_");
                let kind = kind.filter(|_| id("dmId") == Some(*dm))?;
                let row = || Some(Box::new(read(&body["message"])?));
                return Some(Heard(match kind {
                    "new" => What::New(row()?),
                    "edit" => What::Replaced(row()?),
                    "delete" => What::Done(Change::Deleted(id("messageId")?)),
                    _ => return None,
                }));
            }
        };
        let what = match kind {
            "update" => What::Done(Change::Updated {
                message: id("messageId")?,
                what: Box::new(Update::heard(body)),
            }),
            "edit" => {
                let message = found()?;
                let update = message.plain.is_some().then(|| Box::new(Update::heard(body)));
                What::Edited { message, content: body["content"].as_str()?.to_owned(), update }
            }
            "delete" => What::Done(Change::Deleted(id("messageId")?)),
            "pin" => {
                let pin = read::<PinRow>(body)?.pin();
                What::Done(Change::Pinned { message: id("messageId")?, pin })
            }
            "link_previews" => What::Embeds {
                message: found()?,
                previews: body["link_previews"].as_str().map(String::from),
            },
            "reaction_add" => {
                let row: ReactionRow = read(&body["reaction"])?;
                What::Reacted { message: timeline.find(row.message_id)?.clone(), row }
            }
            "reaction_remove" => What::Done(Change::Unreacted {
                message: id("messageId")?,
                reaction: id("reactionId")?,
            }),
            _ => return None,
        };
        Some(Heard(what))
    }

    /// Whether an event says that what was here is something else now, as when an archive's brought in: it's to be asked for again.
    pub fn is_other(&self, kind: &str, body: &Value) -> bool {
        let With::Channel { id } = self.with else { return false };
        kind == "guild_history_changed" && body["channelId"].as_i64() == Some(id)
    }

    /// None if there's nothing to see of it.
    pub async fn open(&self, heard: Heard) -> Result<Option<Change>> {
        let change = match heard.0 {
            What::Done(change) => Some(change),
            What::Group => {
                if let With::Group { id } = &self.with {
                    self.chats.open_group(id).await?;
                }
                None
            }
            What::New(row) => {
                let reader = self.reader([row.epoch, row.parent_epoch]).await?;
                let message = crate::server::heavy(move || reader.message(*row)).await;
                Some(Change::New(Box::new(message)))
            }
            What::Replaced(row) => {
                let message = self.open_rows(vec![*row]).await?.pop();
                message.map(|message| Change::Replaced(Box::new(message)))
            }
            What::Edited { message, content, update } => {
                let reader = self.reader([message.epoch]).await?;
                let open = move || {
                    let of = Self::sealed(&message).ok()?;
                    let of = Sealed { content: &content, is_edited: true, ..of };
                    let text = reader.text(&of);
                    Some(Change::Edited(Box::new(Edit {
                        message: of.id,
                        at: now(),
                        is_misplaced: text.is_misplaced(&of, Some(now())),
                        is_unsigned: text.is_unsigned,
                        sent_id: text.sent_id(),
                        body: text.body,
                        content: content.as_str().into(),
                        update,
                    })))
                };
                crate::server::heavy(open).await
            }
            What::Reacted { message, row } => {
                let reader = self.reader([message.epoch]).await?;
                let open = move || {
                    let of = Self::sealed(&message).ok()?;
                    let reaction = reader.reactions(&of, &[row]).pop()?;
                    Some(Change::Reacted { message: of.id, reaction })
                };
                crate::server::heavy(open).await
            }
            What::Embeds { message, previews } => {
                let reader = self.reader([message.epoch]).await?;
                let open = move || {
                    let of = Self::sealed(&message).ok()?;
                    let shown = message.body.text()?;
                    let previews = previews.map(|previews| reader.embeds(&of, shown, &previews));
                    let embeds = previews.unwrap_or_default();
                    let content = message.content.clone();
                    Some(Change::Embeds { message: of.id, content, embeds })
                };
                crate::server::heavy(open).await
            }
        };
        Ok(change)
    }
}

/// Of the message that a thread in this channel was started from.
fn thread_change(kind: &str, body: &Value, channel: i64, timeline: &Timeline) -> Option<Heard> {
    let (message, thread) = match kind {
        "update" => {
            let thread: Thread =
                read(&body["thread"]).filter(|it: &Thread| it.parent_id == channel)?;
            (thread.starter_message_id?, Some(thread))
        }
        "delete" if body["channelId"].as_i64() == Some(channel) => {
            let id = body["threadId"].as_i64()?;
            let is_it = |one: &&Arc<Message>| {
                let thread = one.plain.as_ref().and_then(|plain| plain.thread.as_ref());
                thread.is_some_and(|thread| thread.id == id)
            };
            (timeline.messages().iter().find(is_it)?.id.stored()?, None)
        }
        _ => return None,
    };
    let what = Box::new(Update::thread(thread));
    Some(Heard(What::Done(Change::Updated { message, what })))
}
