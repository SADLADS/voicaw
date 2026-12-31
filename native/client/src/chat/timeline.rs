//! The messages of a chat that are here, in order, and what happens to them. All of it is quick: the list on screen
//! has this, and what takes time (`Chat`) gives it changes.

use std::collections::HashSet;
use std::sync::Arc;

use super::conversation::Page;
use super::message::{Body, Id, Message, Pin, Reaction};
use super::plain::Update;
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
    /// Besides its text, where the server reads along.
    Updated {
        message: i64,
        what: Box<Update>,
    },
    /// All of them: a poll that didn't say who chose what until it was over.
    Votes {
        message: i64,
        reactions: Vec<Reaction>,
        hidden_voters: Option<usize>,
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
    /// Besides its text, where the server reads along.
    pub(super) update: Option<Box<Update>>,
}

impl Message {
    /// As it is after that.
    pub fn with(&self, edit: &Edit) -> Self {
        let mut message = Self {
            is_edited: true,
            edited_at: Some(edit.at),
            // They're made again for the new text. A server that reads along says so if there are others.
            embeds: if self.plain.is_some() { self.embeds.clone() } else { Vec::new() },
            body: edit.body.clone(),
            content: edit.content.clone(),
            is_misplaced: edit.is_misplaced,
            is_unsigned: edit.is_unsigned,
            sent_id: edit.sent_id.clone(),
            ..self.clone()
        };
        if let Some(update) = &edit.update {
            message.update(update);
        }
        message
    }

    fn update(&mut self, what: &Update) {
        let Some(plain) = &self.plain else { return };
        self.plain = Some(plain.with(what).into());
        if let Some(previews) = &what.previews {
            self.embeds.clone_from(previews);
        }
    }
}

/// Messages are shared, so that one can be drawn while the list changes.
#[derive(Default)]
pub struct Timeline {
    messages: Vec<Arc<Message>>,
    /// What bots said to them alone, the oldest first.
    private: Vec<Arc<Message>>,
    /// Those that another one before them is a copy of.
    copies: HashSet<i64>,
    /// Whether there are older ones on the server.
    pub has_more: bool,
    /// Whether there are newer ones, after somebody was brought to one from long ago: what's written meanwhile comes with them.
    has_newer: bool,
    is_by_time: bool,
}

impl Timeline {
    /// Of a channel: what was brought in from elsewhere has old times, but new ids (`utils/messageOrder.js`).
    pub fn by_time() -> Self {
        Self { is_by_time: true, ..Self::default() }
    }

    /// Where a stored one goes among the others.
    fn place(&self, message: &Message) -> Option<(i64, i64)> {
        Some((if self.is_by_time { message.at } else { 0 }, message.id.stored()?))
    }

    pub fn has_newer(&self) -> bool {
        self.has_newer
    }

    /// The oldest first. What's on its way is at the end.
    pub fn messages(&self) -> &[Arc<Message>] {
        &self.messages
    }

    /// What bots said to them alone. What's after the page somebody was brought to isn't shown.
    pub fn private(&self) -> &[Arc<Message>] {
        let last = self.messages.last().filter(|_| self.has_newer);
        let count = self.private.partition_point(|one| last.is_none_or(|last| one.at <= last.at));
        &self.private[..count]
    }

    pub fn find(&self, id: i64) -> Option<&Arc<Message>> {
        // A message that's being talked about is nearly always a new one.
        self.messages.iter().rev().find(|message| message.id == Id::Stored(id))
    }

    /// The oldest that's stored: older ones are asked for from here.
    pub fn oldest(&self) -> Option<i64> {
        self.messages.iter().find_map(|message| message.id.stored())
    }

    /// The newest that's stored: newer ones are asked for from here.
    pub fn latest(&self) -> Option<i64> {
        self.messages.iter().rev().find_map(|message| message.id.stored())
    }

    /// The highest number of any: everything here's read up to that.
    pub fn highest(&self) -> Option<i64> {
        self.messages.iter().filter_map(|message| message.id.stored()).max()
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

    /// The page around a message, in place of all that's here but what's on its way.
    pub fn around(&mut self, page: Page, has_newer: bool) {
        self.messages.retain(|message| message.id.stored().is_none());
        self.has_newer = has_newer;
        self.older(page.messages, page.has_more);
    }

    /// The page after the latest one here.
    pub fn newer(&mut self, page: Vec<Message>, has_newer: bool) {
        for message in page {
            if self.find_id(&message.id).is_none() {
                self.arrived(message);
            }
        }
        self.has_newer = has_newer;
    }

    /// The newest page again, for whatever was missed. From its oldest message on, it's as the server has it now;
    /// if it doesn't reach back to what's here, more was missed than a page, and older ones are asked for again.
    /// Gives those that weren't here. It's asked for and merged in the same row as events are (`Chat::hear`), so
    /// that whatever happens meanwhile comes after it.
    pub fn newest(&mut self, page: Vec<Message>, is_full: bool) -> Vec<Arc<Message>> {
        let Some(first) = page.first().and_then(|message| self.place(message)) else {
            return Vec::new();
        };
        if self.has_newer {
            return Vec::new();
        }
        let old = std::mem::take(&mut self.messages);
        let (stored, mut sending): (Vec<_>, Vec<_>) =
            old.into_iter().partition(|message| message.id.stored().is_some());
        let last = stored.last().and_then(|message| self.place(message));
        let is_gap = is_full && last.is_some_and(|last| first > last);
        let before = stored.partition_point(|message| self.place(message) < Some(first));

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
        let first = page.first().and_then(|message| self.place(message));
        self.has_newer = false;
        self.newest(page, false);
        let mut messages = std::mem::take(&mut self.messages);
        messages.retain(|message| {
            let place = self.place(message);
            place.is_none() || first.is_some() && place >= first
        });
        self.messages = messages;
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
        let at = self.messages.partition_point(|one| self.place(one) < self.place(&message));
        self.messages.insert(at, Arc::new(message));
        self.messages.append(&mut sending);
        self.look_for_copies();
    }

    /// Whether it changed anything here.
    pub fn apply(&mut self, change: Change) -> bool {
        if let Some(is_changed) = self.apply_private(&change) {
            return is_changed;
        }
        let id = match &change {
            Change::New(message) => {
                let is_new = !self.has_newer && self.find_id(&message.id).is_none();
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
            | Change::Updated { message, .. }
            | Change::Votes { message, .. }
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
            Change::Updated { what, .. } => message.update(&what),
            Change::Votes { reactions, hidden_voters, .. } => {
                message.reactions = reactions;
                message.update(&Update::voters(hidden_voters));
            }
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

    /// None if it isn't about one of those that bots wrote to them alone.
    fn apply_private(&mut self, change: &Change) -> Option<bool> {
        let id = match change {
            Change::New(message) | Change::Replaced(message) => match message.id {
                Id::Private(id) => id,
                _ => return None,
            },
            Change::Deleted(id) => *id,
            _ => return None,
        };
        let at = self.private.iter().position(|one| one.id == Id::Private(id));
        match (change, at) {
            (Change::Deleted(_), Some(at)) => drop(self.private.remove(at)),
            (Change::Deleted(_), None) => return None,
            (Change::Replaced(message), Some(at)) => {
                self.private[at] = Arc::new((**message).clone())
            }
            (Change::New(message), None) => {
                let at = self.private.partition_point(|one| one.at <= message.at);
                self.private.insert(at, Arc::new((**message).clone()));
            }
            _ => return Some(false),
        }
        Some(true)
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
