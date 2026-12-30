//! One chat: asking for its messages, and writing to it.

use std::sync::{Arc, PoisonError};

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use super::brief::Onward;
use super::files::{Attached, without_lost};
use super::kept::Following;
use super::links::to_preview;
use super::message::{Body, Id, Message, Parent, Pin, Reaction, ReactionRow, Row};
use super::reader::{Reader, Sealed};
use super::timeline::{Change, Edit};
use super::unsent::Outgoing;
use super::{Chats, Group, Person, Result, Trouble, Trust, nonce, now, read};
use crate::attachment::uploads_in;
use crate::encryption::{Conversation, Embed, Links, as_read};
use crate::server::Failure;

/// Messages are asked for this many at a time.
pub const PAGE: usize = 50;

/// Copies are the same.
#[derive(Clone)]
pub struct Chat {
    pub(super) chats: Chats,
    pub(super) with: With,
}

#[derive(Clone)]
pub(super) enum With {
    /// Notes are with oneself.
    Person {
        id: i64,
        key: Arc<Conversation>,
        trust: Trust,
    },
    Group {
        id: Arc<str>,
    },
    /// The conversation's id, not the bot's. The server reads along.
    Bot {
        id: i64,
    },
}

pub struct Page {
    /// The oldest first.
    pub messages: Vec<Message>,
    /// Whether there may be older ones.
    pub has_more: bool,
}

/// What the server has between two ids, and when one of them was last edited.
#[derive(Deserialize)]
pub(super) struct Count {
    pub rows: u64,
    pub edited: i64,
}

/// What a message said before it was edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub body: Body,
    pub is_unsigned: bool,
    pub at: Option<i64>,
    pub is_edited: bool,
}

impl Chats {
    pub fn notes(&self) -> Result<Chat> {
        let key = Arc::new(Conversation::notes(&self.0.me.encryption)?);
        let with = With::Person { id: self.0.me.id, key, trust: Trust::Verified };
        Ok(Chat { chats: self.clone(), with })
    }

    /// `Err` with how far their keys can be trusted, if that isn't enough.
    pub async fn direct(&self, person: Person) -> Result<Result<Chat, Trust>> {
        let id = person.id;
        let (trust, key) = self
            .heavy(move |inner| {
                let (trust, theirs) = inner.contacts.key_of(&person)?;
                let key = theirs.map(|theirs| Conversation::with(&inner.me.encryption, &theirs));
                Ok::<_, Trouble>((trust, key.transpose()?.map(Arc::new)))
            })
            .await?;
        let chat =
            key.map(|key| Chat { chats: self.clone(), with: With::Person { id, key, trust } });
        Ok(chat.ok_or(trust))
    }

    pub async fn group(&self, id: &str) -> Result<Chat> {
        self.open_group(id).await?;
        Ok(Chat { chats: self.clone(), with: With::Group { id: id.into() } })
    }

    /// `conversation`: its id, not the bot's.
    pub fn bot(&self, conversation: i64) -> Chat {
        Chat { chats: self.clone(), with: With::Bot { id: conversation } }
    }
}

impl Chat {
    /// How the server knows it, for what's on screen (`Presence`).
    pub fn id(&self) -> String {
        match &self.with {
            With::Person { id, .. } => id.to_string(),
            With::Group { id } => format!("group-{id}"),
            With::Bot { id } => format!("bot-dm-{id}"),
        }
    }

    pub fn trust(&self) -> Option<Trust> {
        if let With::Person { trust, .. } = &self.with { Some(*trust) } else { None }
    }

    /// As it last was. None if it isn't a group.
    pub fn as_group(&self) -> Option<Arc<Group>> {
        if let With::Group { id } = &self.with { self.chats.0.opened(id) } else { None }
    }

    /// It's one of these.
    pub fn chats(&self) -> &Chats {
        &self.chats
    }

    pub fn me(&self) -> i64 {
        self.chats.0.me.id
    }

    fn is_with_bot(&self) -> bool {
        matches!(&self.with, With::Bot { .. })
    }

    pub(super) fn is_notes(&self) -> bool {
        matches!(&self.with, With::Person { id, .. } if *id == self.me())
    }

    /// What opens messages of these epochs. A group's asked for again if there's a newer key than those here.
    pub(super) async fn reader(
        &self,
        epochs: impl IntoIterator<Item = Option<i64>>,
    ) -> Result<Reader> {
        let id = match &self.with {
            With::Person { id, key, .. } => {
                return Ok(Reader::Direct { key: key.clone(), me: self.me(), with: *id });
            }
            With::Group { id } => id,
            With::Bot { .. } => return Ok(Reader::Plain),
        };
        let group = match self.chats.0.opened(id) {
            Some(group) if epochs.into_iter().flatten().all(|epoch| group.key(epoch).is_some()) => {
                group
            }
            _ => self.chats.open_group(id).await?,
        };
        Ok(Reader::Group(group))
    }

    pub(super) async fn open_rows(&self, rows: Vec<Row>) -> Result<Vec<Message>> {
        let reader = self.reader(rows.iter().flat_map(|row| [row.epoch, row.parent_epoch])).await?;
        let open = move || rows.into_iter().map(|row| reader.message(row)).collect();
        Ok(crate::server::heavy(open).await)
    }

    async fn open_row(&self, row: Value) -> Result<Message> {
        let row = read(&row).ok_or_else(odd_answer)?;
        self.open_rows(vec![row]).await?.pop().ok_or(Trouble::Refused)
    }

    fn messages(&self) -> String {
        match &self.with {
            With::Person { id, .. } => format!("dm-messages/{id}"),
            With::Group { id } => format!("group-dms/{id}/messages"),
            With::Bot { id } => format!("bot-dms/{id}/messages"),
        }
    }

    pub(super) async fn rows(&self, before: Option<i64>, limit: usize) -> Result<Vec<Row>> {
        let before = before.map(|id| format!("&before={id}")).unwrap_or_default();
        let path = format!("{}?limit={limit}{before}", self.messages());
        Ok(self.chats.0.server.get(path).send().await?)
    }

    /// For each of these ranges of ids (the oldest first, none in another).
    pub(super) async fn counts(&self, ranges: Vec<(i64, i64)>) -> Result<Vec<Count>> {
        #[derive(Deserialize)]
        struct Answer {
            ranges: Vec<Count>,
        }
        let (path, asked) = (format!("{}/ranges", self.messages()), ranges.len());
        let request = self.chats.0.server.post(path, &json!({ "ranges": ranges }));
        let Answer { ranges } = request.send().await?;
        if ranges.len() == asked { Ok(ranges) } else { Err(odd_answer()) }
    }

    /// The newest messages, or those before one, from the server.
    pub async fn page(&self, before: Option<i64>) -> Result<Page> {
        let rows = self.rows(before, PAGE).await?;
        let has_more = rows.len() >= PAGE;
        Ok(Page { messages: self.open_rows(rows).await?, has_more })
    }

    /// The same of what this device kept, at once, to be read only. None if it's nothing.
    pub async fn kept_page(&self, before: Option<i64>) -> Result<Option<Page>> {
        let name = self.id();
        self.chats.heavy(move |inner| inner.offline.page(&name, before, PAGE)).await
    }

    /// Keeps it for when the server can't be reached. None with a bot: there's no copy of what's said there.
    pub fn follow(&self) -> Option<Following> {
        let follow = || Following::new(self.chats.0.offline.clone(), self.clone());
        (!self.is_with_bot()).then(follow)
    }

    /// How it's shown until it's stored. `nonce`: the same every time it's tried, so that it's stored once.
    pub fn draft(&self, nonce: &str, text: &str, reply_to: Option<&Message>) -> Message {
        let nonce: Arc<str> = nonce.into();
        let me = &self.chats.0.me;
        Message {
            id: Id::Sending(nonce.clone()),
            nonce: Some(nonce),
            by: me.id,
            by_name: me.username.as_str().into(),
            at: now(),
            body: Body::Text(text.into()),
            parent: reply_to.and_then(|message| {
                Some(Parent {
                    id: message.id.stored()?,
                    by: Some(message.by),
                    by_name: Some(message.by_name.clone()),
                    body: Some(message.body.clone()),
                    system: None,
                })
            }),
            is_edited: false,
            edited_at: None,
            pin: None,
            reactions: Vec::new(),
            embeds: Vec::new(),
            plain: self.is_with_bot().then(Arc::default),
            is_misplaced: false,
            is_unsigned: false,
            sent_id: None,
            files: Arc::default(),
            content: "".into(),
            epoch: None,
        }
    }

    /// Encrypts it and sends it. In a group the key's renewed first if its members have changed.
    pub async fn send(&self, nonce: &str, text: &str, reply_to: Option<i64>) -> Result<Message> {
        let text: Arc<str> = text.into();
        let links = Links { reply_to, edit_of: None };
        let mut body = json!({ "replyTo": reply_to, "uploads": uploads_in(&text), "nonce": nonce });
        let row = match &self.with {
            With::Person { id, key, .. } => {
                body["recipient_id"] = (*id).into();
                body["content"] = key.seal((self.me(), *id), &text, links, now()).into();
                self.chats.0.server.post("dm-send", &body).send().await?
            }
            With::Bot { .. } => {
                let body = json!({ "content": &*text, "nonce": nonce });
                self.chats.0.server.post(self.messages(), &body).send().await?
            }
            With::Group { id } => {
                let mut group = match self.chats.0.opened(id) {
                    Some(group) => group,
                    None => self.chats.open_group(id).await?,
                };
                let mut is_again = false;
                loop {
                    let (epoch, now_open) = self.chats.epoch_now(group).await?;
                    let text = text.clone();
                    let content = self.chats.heavy(move |inner| {
                        let key = now_open.key(epoch).ok_or(Trouble::Refused)?;
                        Ok::<_, Trouble>(key.seal_message(
                            inner.me.id,
                            &inner.me.identity,
                            &text,
                            links,
                            now(),
                        ))
                    });
                    body["content"] = content.await?.into();
                    body["epoch"] = epoch.into();
                    let path = format!("group-dms/{id}/messages");
                    match self.chats.0.server.post(path, &body).send().await.map_err(Trouble::from)
                    {
                        // The members changed meanwhile.
                        Err(trouble) if trouble.is_conflict() && !is_again => {
                            is_again = true;
                            group = self.chats.open_group(id).await?;
                        }
                        sent => break sent?,
                    }
                }
            }
        };
        let mut message = self.open_row(row).await?;
        message.nonce = Some(nonce.into());
        Ok(message)
    }

    /// What of it couldn't be sent. `here`: all that's in it.
    pub fn unsent(&self, here: &[Arc<Message>]) -> Vec<Arc<Message>> {
        self.chats.0.unsent.of(&self.id(), here)
    }

    /// Tells whenever something couldn't be sent, or is sent after all, here or in another chat.
    pub fn unsent_changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.chats.0.unsent.changes()
    }

    /// What was typed in it when it was last left, with the files that are still there.
    pub fn typed(&self) -> String {
        let typed = self.chats.0.typed.lock().unwrap_or_else(PoisonError::into_inner);
        let typed = typed.get(&self.id()).cloned().unwrap_or_default();
        without_lost(&typed, &self.files())
    }

    pub fn keep_typed(&self, text: &str) {
        let mut typed = self.chats.0.typed.lock().unwrap_or_else(PoisonError::into_inner);
        if text.trim().is_empty() {
            typed.remove(&self.id());
        } else {
            typed.insert(self.id(), text.to_owned());
        }
    }

    /// What waits in it to be sent on.
    pub fn onward(&self) -> Option<Onward> {
        let onward = self.chats.0.onward.lock().unwrap_or_else(PoisonError::into_inner);
        onward.get(&self.id()).cloned()
    }

    /// It was sent, or won't be.
    pub fn forget_onward(&self) {
        self.chats.set_onward(&self.id(), None);
    }

    /// Tells whenever that's another, here or in another chat.
    pub fn onward_changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.chats.0.onward_changed.subscribe()
    }

    /// Tells the others that something's being typed: when, never what. Gives whether it's too soon after the last time.
    pub async fn tell_typing(&self) -> bool {
        // The server doesn't tell bots.
        if self.is_notes() || self.is_with_bot() {
            return false;
        }
        let telling = self.chats.0.server.post("typing", &json!({ "chatId": self.id() })).done();
        // It's only a hint: nobody has to hear of anything else that's wrong.
        telling.await.is_err_and(|failure| failure.status == Some(429))
    }

    /// To be sent, or sent again, and how it's shown meanwhile. `newest`: the last there is in the chat.
    pub fn outgoing(
        &self,
        text: &str,
        files: &[Attached],
        reply_to: Option<&Message>,
        newest: i64,
    ) -> (Outgoing, Message) {
        let nonce: Arc<str> = nonce().into();
        let mut message = self.draft(&nonce, text, reply_to);
        message.files = files.into();
        (Outgoing::new(message.clone(), nonce, newest), message)
    }

    /// One that couldn't be sent, which it isn't any more. It may have arrived after all.
    pub fn take_unsent(&self, nonce: &str) -> Option<(Outgoing, Message)> {
        let one = self.chats.0.unsent.take(&self.id(), nonce)?;
        let message = one.sending(now());
        Some((one, message))
    }

    /// Sends it once its files are uploaded, or keeps it as one that couldn't be.
    pub async fn send_or_keep(&self, one: Outgoing) -> Result<Message> {
        let reply_to = one.message().parent.as_ref().map(|parent| parent.id);
        let sent = async {
            self.upload(one.uploads()).await?;
            let text = one.sent_text().ok_or(Trouble::Refused)?;
            self.send(one.nonce(), &text, reply_to).await
        };
        let sent = sent.await;
        if sent.is_err() {
            self.chats.0.unsent.keep(&self.id(), one);
        }
        sent
    }

    /// Of a message that's stored. `Err` for one that's on its way.
    pub(super) fn sealed(message: &Message) -> Result<Sealed<'_>> {
        Ok(Sealed {
            content: &message.content,
            id: message.id.stored().ok_or(Trouble::Refused)?,
            by: message.by,
            epoch: message.epoch,
            reply_to: message.parent.as_ref().map(|parent| parent.id),
            is_edited: message.is_edited,
        })
    }

    /// `Err` with a bot: there's nothing of that.
    fn path(&self, direct: &str, group: &str, id: i64, rest: &str) -> Result<String> {
        let start = match self.with {
            With::Person { .. } => direct,
            With::Group { .. } => group,
            With::Bot { .. } => return Err(Trouble::Refused),
        };
        Ok(format!("{start}/{id}{rest}"))
    }

    /// A new text for one of our own.
    pub async fn edit(&self, message: &Message, text: &str) -> Result<Change> {
        let of = Self::sealed(message)?;
        let (id, epoch) = (of.id, of.epoch);
        if self.is_with_bot() {
            let path = format!("{}/{id}", self.messages());
            let request = self.chats.0.server.ask(Method::PUT, path);
            let row = request.with(&json!({ "content": text })).send().await?;
            return Ok(Change::Replaced(Box::new(self.open_row(row).await?)));
        }
        // It still answers what it did.
        let links = Links { reply_to: of.reply_to, edit_of: Some(id) };
        let reader = self.reader([epoch]).await?;
        let sealed: Arc<str> = text.into();
        let content = self.chats.heavy(move |inner| match &reader {
            Reader::Plain => Err(Trouble::Refused),
            Reader::Direct { key, me, with } => {
                Ok::<_, Trouble>(key.seal((*me, *with), &sealed, links, now()))
            }
            Reader::Group(group) => {
                let key = epoch.and_then(|epoch| group.key(epoch)).ok_or(Trouble::Refused)?;
                Ok(key.seal_message(inner.me.id, &inner.me.identity, &sealed, links, now()))
            }
        });
        let content = content.await?;
        let path = self.path("update-message", "group-dm-messages", id, "")?;
        let body = json!({ "content": content, "uploads": uploads_in(text) });
        self.chats.0.server.ask(Method::PUT, path).with(&body).done().await?;
        Ok(Change::Edited(Box::new(Edit {
            message: id,
            body: Body::Text(text.into()),
            at: now(),
            is_misplaced: false,
            is_unsigned: false,
            sent_id: None,
            content: content.into(),
        })))
    }

    pub async fn delete(&self, message: i64) -> Result<Change> {
        let path = match self.with {
            With::Bot { .. } => format!("{}/{message}", self.messages()),
            _ => self.path("messages", "group-dm-messages", message, "")?,
        };
        self.chats.0.server.ask(Method::DELETE, path).done().await?;
        Ok(Change::Deleted(message))
    }

    pub async fn react(&self, message: &Message, emoji: &str) -> Result<Change> {
        let of = Self::sealed(message)?;
        let (id, by, epoch) = (of.id, of.by, of.epoch);
        let reader = self.reader([epoch]).await?;
        let given: Arc<str> = emoji.into();
        let emoji = given.clone();
        let content = self.chats.heavy(move |inner| match &reader {
            Reader::Plain => Err(Trouble::Refused),
            Reader::Direct { key, me, with } => {
                Ok(key.seal_reaction(id, *me, Reader::people(*me, *with, by), &given)?)
            }
            Reader::Group(group) => {
                let key = epoch.and_then(|epoch| group.key(epoch)).ok_or(Trouble::Refused)?;
                Ok::<_, Trouble>(key.seal_reaction(id, inner.me.id, &inner.me.identity, &given)?)
            }
        });
        let content = content.await?;
        let server = &self.chats.0.server;
        let request = match &self.with {
            With::Person { .. } => {
                server.post("dm-reactions", &json!({ "messageId": id, "content": content }))
            }
            With::Bot { .. } => return Err(Trouble::Refused),
            With::Group { .. } => server
                .post(format!("group-dm-messages/{id}/reactions"), &json!({ "content": content })),
        };
        let ReactionRow { id: reaction, timestamp: at, .. } = request.send().await?;
        let reaction = Reaction { id: reaction, by: self.me(), emoji, at };
        Ok(Change::Reacted { message: id, reaction })
    }

    pub async fn unreact(&self, message: i64, reaction: i64) -> Result<Change> {
        let path = self.path("dm-reactions", "group-dm-reactions", reaction, "")?;
        self.chats.0.server.ask(Method::DELETE, path).done().await?;
        Ok(Change::Unreacted { message, reaction })
    }

    /// The poll that this is closes after so many seconds: the server says so then, and learns no more of it.
    pub async fn time_poll(&self, message: i64, lasts: i64) -> Result<()> {
        let path = self.path("polls/dm", "polls/group", message, "/timer")?;
        Ok(self.chats.0.server.post(path, &json!({ "duration": lasts })).done().await?)
    }

    /// The same, once its text says that it's closed.
    pub async fn end_poll(&self, message: i64) -> Result<()> {
        let path = self.path("polls/dm", "polls/group", message, "/end")?;
        Ok(self.chats.0.server.post(path, &json!({})).done().await?)
    }

    /// The last pinned first.
    pub async fn pins(&self) -> Result<Vec<Message>> {
        let path = match &self.with {
            With::Person { id, .. } => format!("dm-pins/{id}"),
            With::Group { id } => format!("group-dms/{id}/pins"),
            With::Bot { .. } => return Err(Trouble::Refused),
        };
        let rows = self.chats.0.server.get(path).send().await?;
        self.open_rows(rows).await
    }

    pub async fn set_pinned(&self, message: i64, is_pinned: bool) -> Result<Change> {
        let method = if is_pinned { Method::PUT } else { Method::DELETE };
        let path = self.path("dm-messages", "group-dm-messages", message, "/pin")?;
        let pin: PinRow = self.chats.0.server.ask(method, path).send().await?;
        Ok(Change::Pinned { message, pin: pin.pin() })
    }

    /// What it said before, the oldest first.
    pub async fn versions(&self, message: &Message) -> Result<Vec<Version>> {
        #[derive(Deserialize)]
        struct Answer {
            versions: Vec<Row>,
        }
        #[derive(Deserialize)]
        struct Row {
            content: String,
            written_at: Option<i64>,
            #[serde(default)]
            edited: i64,
        }
        let of = Self::sealed(message)?;
        let path = self.path("dm-messages", "group-dm-messages", of.id, "/edits")?;
        let Answer { versions } = self.chats.0.server.get(path).send().await?;
        let reader = self.reader([of.epoch]).await?;
        let open = |row: Row| {
            let is_edited = row.edited != 0;
            let text = reader.text(&Sealed { content: &row.content, is_edited, ..of });
            Version {
                body: text.body,
                is_unsigned: text.is_unsigned,
                at: row.written_at,
                is_edited,
            }
        };
        Ok(versions.into_iter().map(open).collect())
    }

    /// Up to this message. Gives the oldest that wasn't read until now, where the line goes that says so.
    pub async fn mark_read(&self, newest: i64) -> Result<Option<i64>> {
        #[derive(Deserialize)]
        struct Answer {
            first_unread_id: Option<i64>,
        }
        if self.is_notes() {
            return Ok(None);
        }
        let server = &self.chats.0.server;
        let request = match &self.with {
            With::Person { id, .. } => server.ask(Method::POST, format!("dm-mark-read/{id}")),
            With::Group { id } => {
                server.post(format!("group-dms/{id}/read"), &json!({ "messageId": newest }))
            }
            With::Bot { id } => {
                server.post(format!("bot-dms/{id}/read"), &json!({ "messageId": newest }))
            }
        };
        let Answer { first_unread_id } = request.send().await?;
        Ok(first_unread_id)
    }

    /// Looks at the pages that the links in one of our own lead to, and gives everybody previews of them. None if there's nothing
    /// to show, as with a bot. Those pages' sites learn that somebody looks: not to be done if Settings → Privacy says so.
    pub async fn preview(&self, message: &Message) -> Result<Option<Change>> {
        if self.is_with_bot() {
            return Ok(None);
        }
        let server = &self.chats.0.server;
        let Some(text) = message.body.text() else { return Ok(None) };
        let links = to_preview(text, server.place());
        let embeds = self.chats.0.pages.previews(links).await;
        if embeds.is_empty() { Ok(None) } else { self.set_embeds(message, embeds).await }
    }

    /// Pictures of the links in one of our own. None if there's nothing to show.
    pub async fn set_embeds(
        &self,
        message: &Message,
        embeds: Vec<Embed>,
    ) -> Result<Option<Change>> {
        let of = Self::sealed(message)?;
        let (id, epoch, content) = (of.id, of.epoch, message.content.clone());
        let reader = self.reader([epoch]).await?;
        let (stored, text) = (content.clone(), message.body.text().cloned());
        let sealed = self.chats.heavy(move |inner| {
            let sealed = match &reader {
                Reader::Plain => None,
                Reader::Direct { key, me, with } => {
                    key.seal_previews(id, (*me, *with), &stored, &embeds)
                }
                Reader::Group(group) => epoch.and_then(|epoch| group.key(epoch)).and_then(|key| {
                    key.seal_previews(id, inner.me.id, &inner.me.identity, &stored, &embeds)
                }),
            };
            (sealed, as_read(&embeds, &stored, text.as_deref().unwrap_or_default()))
        });
        let (Some(previews), embeds) = sealed.await else { return Ok(None) };
        let path = self.path("dm-messages", "group-dm-messages", id, "/link-previews")?;
        let body = json!({ "previews": previews });
        self.chats.0.server.ask(Method::PUT, path).with(&body).done().await?;
        Ok(Some(Change::Embeds { message: id, content, embeds }))
    }
}

#[derive(Deserialize)]
pub(super) struct PinRow {
    pinned_at: Option<i64>,
    pinned_by: Option<i64>,
}

impl PinRow {
    pub fn pin(&self) -> Option<Pin> {
        self.pinned_at.map(|at| Pin { at, by: self.pinned_by })
    }
}

/// The server said something else than it should.
fn odd_answer() -> Trouble {
    Trouble::Server(Failure::odd())
}
