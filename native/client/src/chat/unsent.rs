//! What couldn't be sent, for as long as somebody's logged in: only in memory, as encrypted chats' texts stay off the disk
//! (`services/unsentStore.js`, `hooks/useUnsentMessages.js`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::watch;

use super::files::{Attached, Uploads};
use super::message::{Id, Message};

/// A message that's to be sent, or was.
#[derive(Clone, Debug)]
pub struct Outgoing {
    message: Arc<Message>,
    /// What the server knows its retries by, so that it's stored once.
    nonce: Arc<str>,
    /// The newest there was before it. Ids only grow: it has a later one if it did arrive.
    after: i64,
    /// Which of all that were to be sent.
    order: usize,
    uploads: Arc<Uploads>,
}

impl Outgoing {
    /// `newest`: in the chat, as far as that's known.
    pub(super) fn new(message: Message, nonce: Arc<str>, newest: i64) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let order = COUNT.fetch_add(1, Ordering::Relaxed);
        let uploads = Arc::new(Uploads::new(&message.files));
        Self { message: Arc::new(message), nonce, after: newest, order, uploads }
    }

    /// As it's shown while it's on its way, from `now`.
    pub(super) fn sending(&self, now: i64) -> Message {
        let id = Id::Sending(self.nonce.clone());
        Message { id, at: now, ..Message::clone(&self.message) }
    }

    pub(super) fn message(&self) -> &Message {
        &self.message
    }

    pub fn nonce(&self) -> &Arc<str> {
        &self.nonce
    }

    pub(super) fn uploads(&self) -> &Uploads {
        &self.uploads
    }

    /// Its files that are uploaded, and where: whoever has them needn't fetch them.
    pub fn uploaded(&self) -> Vec<(Attached, Arc<str>)> {
        self.uploads.done()
    }

    /// With its files' addresses. None until they have them.
    pub(super) fn sent_text(&self) -> Option<String> {
        self.uploads.sent_text(self.message.body.text().map_or("", |text| text))
    }

    /// Whether this is it: only the answer may have been lost on the way.
    fn is_stored_as(&self, one: &Message) -> bool {
        let is_after = one.id.stored().is_some_and(|id| id > self.after);
        is_after
            && one.by == self.message.by
            && one.body.text().is_some_and(|text| self.sent_text().is_some_and(|it| *it == **text))
    }
}

pub struct Unsent {
    /// By chat, each in the order they were first sent in.
    chats: Mutex<HashMap<String, Vec<Outgoing>>>,
    changed: watch::Sender<()>,
}

impl Default for Unsent {
    fn default() -> Self {
        Self { chats: Mutex::default(), changed: watch::channel(()).0 }
    }
}

impl Unsent {
    /// Tells whenever one comes or goes.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    /// It couldn't be sent.
    pub(super) fn keep(&self, chat: &str, mut one: Outgoing) {
        Arc::make_mut(&mut one.message).id = Id::Unsent(one.nonce.clone());
        let mut chats = self.chats.lock().unwrap_or_else(PoisonError::into_inner);
        let all = chats.entry(chat.to_owned()).or_default();
        let at = all.partition_point(|other| other.order < one.order);
        all.insert(at, one);
        drop(chats);
        self.changed.send_replace(());
    }

    /// To be sent again, or not at all.
    pub(super) fn take(&self, chat: &str, nonce: &str) -> Option<Outgoing> {
        let mut chats = self.chats.lock().unwrap_or_else(PoisonError::into_inner);
        let all = chats.get_mut(chat)?;
        let taken = all.remove(all.iter().position(|one| *one.nonce == *nonce)?);
        drop(chats);
        self.changed.send_replace(());
        Some(taken)
    }

    /// For the end of the chat. `here`: what's in it. Those that turn out to have arrived are forgotten.
    pub(super) fn of(&self, chat: &str, here: &[Arc<Message>]) -> Vec<Arc<Message>> {
        let mut chats = self.chats.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(all) = chats.get_mut(chat) else { return Vec::new() };
        all.retain(|one| !here.iter().rev().any(|message| one.is_stored_as(message)));
        all.iter().map(|one| one.message.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::message::Body;
    use super::*;

    fn message(id: Id, by: i64, text: &str) -> Message {
        Message {
            id,
            by,
            body: Body::Text(text.into()),
            ..Message::notice(Id::Stored(0), 0, 5, Body::Pinned)
        }
    }

    fn outgoing(nonce: &str, text: &str, newest: i64) -> Outgoing {
        let nonce: Arc<str> = nonce.into();
        Outgoing::new(message(Id::Sending(nonce.clone()), 1, text), nonce, newest)
    }

    fn texts(all: &[Arc<Message>]) -> Vec<&str> {
        all.iter().filter_map(|one| Some(&**one.body.text()?)).collect()
    }

    #[test]
    fn they_stay_in_their_chat_in_their_order() {
        let unsent = Unsent::default();
        let mut changes = unsent.changes();
        let (one, two) = (outgoing("1", "one", 0), outgoing("2", "two", 0));
        unsent.keep("7", two);
        assert!(changes.has_changed().unwrap());
        changes.mark_unchanged();
        unsent.keep("7", one);
        unsent.keep("8", outgoing("3", "elsewhere", 0));
        let shown = unsent.of("7", &[]);
        assert_eq!(texts(&shown), ["one", "two"]);
        assert_eq!(shown[0].id, Id::Unsent("1".into()));

        // The first one's sent again, which fails too: it's still the first.
        assert!(unsent.take("7", "3").is_none());
        let one = unsent.take("7", "1").unwrap();
        let sending = one.sending(99);
        assert_eq!((sending.id, sending.at), (Id::Sending("1".into()), 99));
        assert_eq!(texts(&unsent.of("7", &[])), ["two"]);
        unsent.keep("7", one);
        let shown = unsent.of("7", &[]);
        assert_eq!((texts(&shown), shown[0].at), (vec!["one", "two"], 5));
        assert!(changes.has_changed().unwrap());
    }

    #[test]
    fn one_that_did_arrive_is_forgotten() {
        let unsent = Unsent::default();
        unsent.keep("7", outgoing("1", "ok", 4));
        let is_kept = |id, by, text| {
            !unsent.of("7", &[Arc::new(message(Id::Stored(id), by, text))]).is_empty()
        };
        // The same was said before, by somebody else, or something else was.
        assert!(is_kept(4, 1, "ok") && is_kept(5, 2, "ok") && is_kept(5, 1, "okay"));
        assert!(!is_kept(5, 1, "ok"));
        assert!(unsent.of("7", &[]).is_empty());
    }
}
