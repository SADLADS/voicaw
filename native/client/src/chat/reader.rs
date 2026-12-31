//! Opens what the server sends of a chat, and checks that it's from who it says.

use std::sync::Arc;

use super::Group;
use super::message::{Body, Id, Message, Parent, Pin, Reaction, ReactionRow, Row};
use super::plain::{Plain, Webhook};
use crate::encryption::{
    Conversation, Embed, Links, Refused, Row as SentRow, Sent, Signature, from_server,
};

/// Everything it takes, so that it can go to another thread.
#[derive(Clone)]
pub(super) enum Reader {
    Direct {
        key: Arc<Conversation>,
        me: i64,
        with: i64,
    },
    Group(Arc<Group>),
    /// Nothing's encrypted.
    Plain,
}

/// A text the server sends, with what it says of it.
#[derive(Clone, Copy)]
pub(super) struct Sealed<'a> {
    pub content: &'a str,
    pub id: i64,
    pub by: i64,
    pub epoch: Option<i64>,
    pub reply_to: Option<i64>,
    pub is_edited: bool,
}

pub(super) struct Text {
    pub body: Body,
    pub is_unsigned: bool,
    pub sent: Option<Sent>,
}

impl Text {
    fn only(body: Body) -> Self {
        Self { body, is_unsigned: false, sent: None }
    }

    /// Whether it's not what the server says it is. `at`: when it was sent, or edited if it was.
    pub fn is_misplaced(&self, of: &Sealed, at: Option<i64>) -> bool {
        let Sealed { id, reply_to, is_edited, .. } = *of;
        let row = SentRow { id, reply_to, edited: is_edited, at };
        self.sent.as_ref().is_some_and(|sent| !sent.fits(&row))
    }

    pub fn sent_id(&self) -> Option<Arc<str>> {
        self.sent.as_ref().map(|sent| sent.id.as_str().into())
    }
}

impl Reader {
    /// Between whom it is, by who wrote it: to the other one.
    pub(super) fn people(me: i64, with: i64, by: i64) -> (i64, i64) {
        (by, if by == me { with } else { me })
    }

    pub fn text(&self, of: &Sealed) -> Text {
        match self {
            Self::Plain => Text::only(Body::Text(of.content.into())),
            Self::Direct { key, me, with } => {
                let Ok((text, sent)) = key.open(Self::people(*me, *with, of.by), of.content) else {
                    return Text::only(Body::Unreadable);
                };
                Text { body: Body::Text(text.into()), is_unsigned: false, sent }
            }
            Self::Group(group) => {
                let links = Links { reply_to: of.reply_to, edit_of: of.is_edited.then_some(of.id) };
                let opened = of.epoch.and_then(|epoch| group.key(epoch)).ok_or(Refused);
                let opened = opened.and_then(|key| {
                    key.open_message(of.by, links, group.log.identity_of(of.by), of.content)
                });
                match opened {
                    Err(Refused) => Text::only(Body::Unreadable),
                    // Without a key to check it with, too: nobody of that id was ever in the group.
                    Ok(opened)
                        if matches!(opened.signature, Signature::Wrong | Signature::Unchecked) =>
                    {
                        Text::only(Body::Forged)
                    }
                    Ok(opened) => Text {
                        body: Body::Text(opened.text.into()),
                        is_unsigned: opened.signature == Signature::Missing,
                        sent: opened.sent,
                    },
                }
            }
        }
    }

    /// Those that open, and are from who the server says. `of`: the message they're on.
    pub fn reactions(&self, of: &Sealed, rows: &[ReactionRow]) -> Vec<Reaction> {
        let open = |row: &ReactionRow| match self {
            Self::Plain => Ok(row.content.clone()),
            Self::Direct { key, me, with } => {
                key.open_reaction(of.id, row.user_id, Self::people(*me, *with, of.by), &row.content)
            }
            Self::Group(group) => {
                let key = of.epoch.and_then(|epoch| group.key(epoch)).ok_or(Refused)?;
                let identity = group.log.identity_of(row.user_id);
                let (emoji, signature) =
                    key.open_reaction(of.id, row.user_id, identity, &row.content)?;
                // Whatever's on a signed message is from after signing came in, so it's signed too.
                let is_since = of.content.starts_with("v2.") || of.content.starts_with("v3.");
                let is_theirs =
                    signature == Signature::Right || signature == Signature::Missing && !is_since;
                if is_theirs { Ok(emoji) } else { Err(Refused) }
            }
        };
        let opened = rows.iter().filter_map(|row| {
            let emoji = open(row).ok()?.into();
            Some(Reaction { id: row.id, by: row.user_id, emoji, at: row.timestamp })
        });
        opened.collect()
    }

    /// `shown`: the message's text, which its previews have to be of.
    pub fn embeds(&self, of: &Sealed, shown: &str, previews: &str) -> Vec<Embed> {
        match self {
            Self::Plain => Vec::new(),
            Self::Direct { key, me, with } => key.open_previews(
                of.id,
                Self::people(*me, *with, of.by),
                of.content,
                shown,
                previews,
            ),
            Self::Group(group) => {
                let key = of.epoch.and_then(|epoch| group.key(epoch));
                let (Some(key), Some(identity)) = (key, group.log.identity_of(of.by)) else {
                    return Vec::new();
                };
                key.open_previews(of.id, of.by, identity, of.content, shown, previews)
            }
        }
    }

    pub fn message(&self, row: Row) -> Message {
        let sealed = row.sealed();
        let content: Arc<str> = sealed.content.into();
        let parent = parent_of(&row);
        let quoted = parent.as_ref().map(|parent| self.text(parent));
        let text = match row.system.as_deref() {
            None => self.text(&sealed),
            Some("poll_end") => Text::only(Body::PollEnded {
                sent_at: row.parent_timestamp,
                // Its result is shown from it, so it has to be its author's.
                poll: quoted
                    .as_ref()
                    .filter(|poll| !poll.is_unsigned)
                    .and_then(|poll| poll.body.text().cloned()),
                votes: parent
                    .as_ref()
                    .map(|poll| self.reactions(poll, &row.poll_reactions))
                    .unwrap_or_default(),
            }),
            Some("group_name") => Text::only(self.rename(&sealed)),
            Some("call") => Text::only(Body::Call(content.clone())),
            Some("pin") => Text::only(Body::Pinned),
            Some("thread") => Text::only(Body::Thread(content.clone())),
            // Something newer than this app.
            Some(_) => Text::only(Body::Unknown),
        };
        let is_plain = matches!(self, Self::Plain);
        let plain = is_plain.then(|| Plain::of(&row).into());
        let shown = text.body.text().zip(row.link_previews.as_deref());
        let sent_at = if sealed.is_edited { row.edited_at } else { Some(row.timestamp) };
        Message {
            id: if is_plain { Id::in_channel(row.id) } else { Id::Stored(row.id) },
            nonce: None,
            by: row.sender_id,
            by_name: named(row.sender_display_name.as_deref(), &row.sender_username),
            at: row.timestamp,
            parent: row.parent_message_id.map(|id| Parent {
                id,
                by: row.parent_sender_id,
                by_name: row.parent_username.as_deref().map(Arc::from),
                body: quoted.filter(|_| row.system.is_none()).map(|quoted| quoted.body),
                system: row.parent_system.as_deref().map(Arc::from),
                webhook: Webhook::new(row.parent_webhook_id, row.parent_webhook_avatar.as_deref()),
            }),
            is_edited: sealed.is_edited,
            edited_at: row.edited_at,
            pin: row.pinned_at.map(|at| Pin { at, by: row.pinned_by }),
            reactions: self.reactions(&sealed, &row.reactions),
            embeds: match shown {
                Some((shown, previews)) => self.embeds(&sealed, shown, previews),
                None if is_plain => {
                    from_server(row.link_embeds.as_array().map_or(&[], Vec::as_slice))
                }
                None => Vec::new(),
            },
            plain,
            is_misplaced: text.is_misplaced(&sealed, sent_at),
            is_unsigned: text.is_unsigned,
            sent_id: text.sent_id(),
            body: text.body,
            epoch: row.epoch,
            files: Arc::default(),
            content,
        }
    }

    fn rename(&self, of: &Sealed) -> Body {
        let Self::Group(group) = self else { return Body::Unreadable };
        let key = of.epoch.and_then(|epoch| group.key(epoch));
        let name =
            key.and_then(|key| key.open_name(of.content, |who| group.log.identity_of(who)).ok());
        match name.filter(|name| name.by == of.by) {
            None => Body::Renamed(None),
            Some(name) if name.is_picture => Body::NewPicture { is_there: name.picture.is_some() },
            Some(name) => Body::Renamed(Some(name.name.into())),
        }
    }
}

/// The message a row's about, if the server sends that too.
fn parent_of(row: &Row) -> Option<Sealed<'_>> {
    if row.parent_system.is_some() {
        return None;
    }
    // A webhook has no account, nor has everybody in an archive that was brought in: only where nothing's encrypted.
    let has_no_account = row.parent_webhook_id.is_some() || row.parent_import_id.is_some();
    Some(Sealed {
        content: row.parent_content.as_deref().filter(|content| !content.is_empty())?,
        id: row.parent_message_id?,
        by: row.parent_sender_id.or(has_no_account.then_some(0))?,
        epoch: row.parent_epoch,
        reply_to: row.parent_reply_to,
        is_edited: row.parent_edited.unwrap_or(0) != 0,
    })
}

fn named(display_name: Option<&str>, username: &str) -> Arc<str> {
    display_name.filter(|name| !name.is_empty()).unwrap_or(username).into()
}
