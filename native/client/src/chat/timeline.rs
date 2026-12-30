//! The messages of a chat that are here, in order, and what happens to them. All of it is quick: the list on screen
//! has this, and what takes time (`Chat`) gives it changes.

use std::collections::HashSet;
use std::sync::Arc;

use super::message::{Body, Id, Message, Pin, Reaction};
use crate::encryption::{Embed, copies};

/// Something that happened to a chat's messages.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    New(Box<Message>),
    /// All of one that's here is as it is in this.
    Replaced(Box<Message>),
    Edited(Box<Edit>),
    Deleted(i64),
    Reacted {
        message: i64,
        reaction: Reaction,
    },
    Unreacted {
        message: i64,
        reaction: i64,
    },
    Pinned {
        message: i64,
        pin: Option<Pin>,
    },
    /// Of the text that was stored as this.
    Embeds {
        message: i64,
        content: Arc<str>,
        embeds: Vec<Embed>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub message: i64,
    pub body: Body,
    pub at: i64,
    pub is_misplaced: bool,
    pub is_unsigned: bool,
    pub sent_id: Option<Arc<str>>,
    pub(super) content: Arc<str>,
}

impl Message {
    /// As it is after that.
    pub fn with(&self, edit: &Edit) -> Self {
        Self {
            is_edited: true,
            edited_at: Some(edit.at),
            // They're made again for the new text.
            embeds: Vec::new(),
            body: edit.body.clone(),
            content: edit.content.clone(),
            is_misplaced: edit.is_misplaced,
            is_unsigned: edit.is_unsigned,
            sent_id: edit.sent_id.clone(),
            ..self.clone()
        }
    }
}

/// Messages are shared, so that one can be drawn while the list changes.
#[derive(Default)]
pub struct Timeline {
    messages: Vec<Arc<Message>>,
    /// Those that another one before them is a copy of.
    copies: HashSet<i64>,
    /// Whether there are older ones on the server.
    pub has_more: bool,
}

impl Timeline {
    /// The oldest first. What's on its way is at the end.
    pub fn messages(&self) -> &[Arc<Message>] {
        &self.messages
    }

    pub fn find(&self, id: i64) -> Option<&Arc<Message>> {
        // A message that's being talked about is nearly always a new one.
        self.messages.iter().rev().find(|message| message.id == Id::Stored(id))
    }

    /// The oldest that's stored: older ones are asked for from here.
    pub fn oldest(&self) -> Option<i64> {
        self.messages.iter().find_map(|message| message.id.stored())
    }

    /// Whether the server delivered a message a second time, or says something of it that its sender doesn't.
    pub fn is_misplaced(&self, message: &Message) -> bool {
        message.is_misplaced || message.id.stored().is_some_and(|id| self.copies.contains(&id))
    }

    fn look_for_copies(&mut self) {
        let sent =
            |message: &'_ Arc<Message>| Some((message.id.stored()?, message.sent_id.clone()?));
        let sent: Vec<_> = self.messages.iter().filter_map(sent).collect();
        self.copies = copies(sent.iter().map(|(id, sent)| (*id, &**sent)));
    }

    /// A page from before the oldest one here, or the first there is.
    pub fn older(&mut self, page: Vec<Message>, has_more: bool) {
        let known: HashSet<Id> = self.messages.iter().map(|message| message.id.clone()).collect();
        let fresh = page.into_iter().filter(|message| !known.contains(&message.id)).map(Arc::new);
        self.messages.splice(0..0, fresh);
        self.has_more = has_more;
        self.look_for_copies();
    }

    /// The newest page again, for whatever was missed. From its oldest message on, it's as the server has it now;
    /// if it doesn't reach back to what's here, more was missed than a page, and older ones are asked for again.
    /// Gives those that weren't here. It's asked for and merged in the same row as events are (`Chat::hear`), so
    /// that whatever happens meanwhile comes after it.
    pub fn newest(&mut self, page: Vec<Message>, is_full: bool) -> Vec<Arc<Message>> {
        let Some(first) = page.first().and_then(|message| message.id.stored()) else {
            return Vec::new();
        };
        let old = std::mem::take(&mut self.messages);
        let (stored, mut sending): (Vec<_>, Vec<_>) =
            old.into_iter().partition(|message| message.id.stored().is_some());
        let last = stored.last().and_then(|message| message.id.stored());
        let is_gap = is_full && last.is_some_and(|last| first > last);
        let before = stored.partition_point(|message| message.id.stored() < Some(first));

        let mut added = Vec::new();
        let mut merged = if is_gap { Vec::new() } else { stored[..before].to_vec() };
        for mut message in page {
            let old = stored[before..].iter().find(|old| old.id == message.id);
            if let Some(old) = old {
                message.nonce.clone_from(&old.nonce);
                let is_same = **old == message;
                merged.push(if is_same { old.clone() } else { Arc::new(message) });
                continue;
            }
            message.nonce = take_sending(&mut sending, &message);
            let message = Arc::new(message);
            added.push(message.clone());
            merged.push(message);
        }
        merged.append(&mut sending);
        self.messages = merged;
        self.has_more |= is_gap;
        self.look_for_copies();
        added
    }

    /// The newest page from the server, where only what this device kept was. Nothing older stays: it may have been
    /// deleted since.
    pub fn replace(&mut self, page: Vec<Message>, has_more: bool) {
        let first = page.first().and_then(|message| message.id.stored()).unwrap_or(i64::MAX);
        self.newest(page, false);
        self.messages.retain(|message| message.id.stored().is_none_or(|id| id >= first));
        self.has_more = has_more;
        self.look_for_copies();
    }

    /// Shown at once, as on its way.
    pub fn sending(&mut self, message: Message) {
        self.messages.push(Arc::new(message));
    }

    /// Its attachments are uploaded, so now it names them.
    pub fn set_text(&mut self, nonce: &str, text: &str) {
        let is_it =
            |message: &Arc<Message>| matches!(&message.id, Id::Sending(id) if **id == *nonce);
        if let Some(message) = self.messages.iter_mut().find(|message| is_it(message)) {
            Arc::make_mut(message).body = Body::Text(text.into());
        }
    }

    /// It's stored, as this one. (What the server told of it by itself may have been quicker.)
    pub fn sent(&mut self, nonce: &str, message: Message) {
        let is_here = self.messages.iter().any(|one| one.id == message.id);
        if is_here {
            self.not_sent(nonce);
        } else {
            self.arrived(message);
        }
    }

    /// It's taken out: whoever sent it keeps it, to try again.
    pub fn not_sent(&mut self, nonce: &str) {
        self.messages.retain(|message| !matches!(&message.id, Id::Sending(id) if **id == *nonce));
    }

    fn arrived(&mut self, mut message: Message) {
        let first = self.messages.partition_point(|message| message.id.stored().is_some());
        let mut sending = self.messages.split_off(first);
        // By its nonce if it's known, else by what it says.
        let given = message.nonce.take();
        let at = sending.iter().position(|one| given.is_some() && one.nonce == given);
        message.nonce = match at {
            Some(at) => sending.remove(at).nonce.clone(),
            None => take_sending(&mut sending, &message),
        };
        // Usually the newest, but answers and events may overtake each other.
        let at = self.messages.partition_point(|one| one.id.stored() < message.id.stored());
        self.messages.insert(at, Arc::new(message));
        self.messages.append(&mut sending);
        self.look_for_copies();
    }

    /// Whether it changed anything here.
    pub fn apply(&mut self, change: Change) -> bool {
        let id = match &change {
            Change::New(message) => {
                let is_new = self.find_id(&message.id).is_none();
                if is_new {
                    self.arrived(Message::clone(message));
                }
                return is_new;
            }
            Change::Deleted(id) => {
                let Some(at) = self.find_id(&Id::Stored(*id)) else { return false };
                self.messages.remove(at);
                self.look_for_copies();
                return true;
            }
            Change::Edited(edit) => edit.message,
            Change::Replaced(message) => {
                let Some(id) = message.id.stored() else { return false };
                id
            }
            Change::Reacted { message, .. }
            | Change::Unreacted { message, .. }
            | Change::Pinned { message, .. }
            | Change::Embeds { message, .. } => *message,
        };
        let Some(at) = self.find_id(&Id::Stored(id)) else { return false };
        let mut message = Message::clone(&self.messages[at]);
        match change {
            Change::Edited(edit) => message = message.with(&edit),
            Change::Replaced(new) => message = Message { nonce: message.nonce, ..*new },
            Change::Reacted { reaction, .. } => {
                if !message.reactions.iter().any(|one| one.id == reaction.id) {
                    message.reactions.push(reaction);
                }
            }
            Change::Unreacted { reaction, .. } => {
                message.reactions.retain(|one| one.id != reaction)
            }
            Change::Pinned { pin, .. } => message.pin = pin,
            Change::Embeds { content, embeds, .. } if message.content == content => {
                message.embeds = embeds
            }
            Change::Embeds { .. } | Change::New(_) | Change::Deleted(_) => {}
        }
        if *self.messages[at] == message {
            return false;
        }
        let has_other_text = self.messages[at].sent_id != message.sent_id;
        self.messages[at] = Arc::new(message);
        if has_other_text {
            self.look_for_copies();
        }
        true
    }

    fn find_id(&self, id: &Id) -> Option<usize> {
        self.messages.iter().rposition(|message| message.id == *id)
    }
}

/// Takes out the one on its way that this is, if there is one, and gives what it was sent as.
fn take_sending(sending: &mut Vec<Arc<Message>>, stored: &Message) -> Option<Arc<str>> {
    let is_it = |one: &Arc<Message>| one.by == stored.by && one.body == stored.body;
    let at = sending.iter().position(is_it)?;
    sending.remove(at).nonce.clone()
}
