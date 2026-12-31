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
use super::plain::Update;
use super::reader::{Reader, Sealed};
use super::timeline::{Change, Edit, Timeline};
use super::unsent::Outgoing;
use super::{Chats, Group, Person, Result, Trouble, Trust, nonce, now, read};
use crate::attachment::uploads_in;
use crate::bots::{self, Outcome};
use crate::commands::{self, Command, Entry, Given, Suggestion};
use crate::encryption::{Conversation, Embed, Links, as_read};
use crate::guilds::Thread;
use crate::i18n::Language;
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
    /// A guild's, or a thread in one. The server reads along.
    Channel {
        id: i64,
    },
}

/// Which of a chat's messages.
#[derive(Clone, Copy)]
enum Which {
    Newest,
    Before(i64),
    After(i64),
    /// That one, and half a page on either side.
    Around(i64),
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

    /// Of a guild, with messages in it, or a thread.
    pub fn channel(&self, id: i64) -> Chat {
        Chat { chats: self.clone(), with: With::Channel { id } }
    }

    /// A thread, and the message it was started from, if there's one and it's still there.
    pub async fn thread(&self, id: i64) -> Result<(Thread, Option<Message>)> {
        let said: Value = self.0.server.get(format!("threads/{id}")).send().await?;
        let thread = read(&said["thread"]).ok_or_else(odd_answer)?;
        let started = match read::<Row>(&said["starter"]) {
            Some(row) => self.channel(id).open_rows(vec![row]).await?.pop(),
            None => None,
        };
        Ok((thread, started))
    }
}

impl Chat {
    /// How the server knows it, for what's on screen (`Presence`).
    pub fn id(&self) -> String {
        match &self.with {
            With::Person { id, .. } => id.to_string(),
            With::Group { id } => format!("group-{id}"),
            With::Bot { id } => format!("bot-dm-{id}"),
            With::Channel { id } => format!("channel-{id}"),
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

    /// The server reads along, and nothing's kept here.
    fn is_plain(&self) -> bool {
        matches!(&self.with, With::Bot { .. } | With::Channel { .. })
    }

    /// For its messages.
    pub fn timeline(&self) -> Timeline {
        if let With::Channel { .. } = &self.with {
            Timeline::by_time()
        } else {
            Timeline::default()
        }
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
            With::Bot { .. } | With::Channel { .. } => return Ok(Reader::Plain),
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
            With::Channel { id } => format!("channels/{id}/messages"),
        }
    }

    pub(super) async fn rows(&self, before: Option<i64>, limit: usize) -> Result<Vec<Row>> {
        self.some(before.map_or(Which::Newest, Which::Before), limit).await
    }

    async fn some(&self, which: Which, limit: usize) -> Result<Vec<Row>> {
        let which = match which {
            Which::Newest => String::new(),
            Which::Before(id) => format!("&before={id}"),
            Which::After(id) => format!("&after={id}"),
            Which::Around(id) => format!("&around={id}"),
        };
        let path = format!("{}?limit={limit}{which}", self.messages());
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

    /// It can be asked for what's around a message, and after it; of others older ones are asked for until it's there.
    pub fn is_channel(&self) -> bool {
        matches!(&self.with, With::Channel { .. })
    }

    /// Those around a message, and whether there may be newer ones. None if it isn't here.
    pub async fn page_around(&self, message: i64) -> Result<Option<(Page, bool)>> {
        let rows = self.some(Which::Around(message), PAGE).await?;
        let Some(at) = rows.iter().position(|row| row.id == message) else { return Ok(None) };
        // The server gives half of them up to it, with it, and half after it.
        let (has_more, has_newer) = (at + 1 >= PAGE / 2, rows.len() - at > PAGE / 2);
        Ok(Some((Page { messages: self.open_rows(rows).await?, has_more }, has_newer)))
    }

    /// Those after a message, and whether there may be newer ones.
    pub async fn page_after(&self, message: i64) -> Result<(Vec<Message>, bool)> {
        let rows = self.some(Which::After(message), PAGE).await?;
        let has_newer = rows.len() >= PAGE;
        Ok((self.open_rows(rows).await?, has_newer))
    }

    /// The same of what this device kept, at once, to be read only. None if it's nothing.
    pub async fn kept_page(&self, before: Option<i64>) -> Result<Option<Page>> {
        let name = self.id();
        self.chats.heavy(move |inner| inner.offline.page(&name, before, PAGE)).await
    }

    /// Keeps it for when the server can't be reached. None with a bot or in a guild: there's no copy of what's said there.
    pub fn follow(&self) -> Option<Following> {
        let follow = || Following::new(self.chats.0.offline.clone(), self.clone());
        (!self.is_plain()).then(follow)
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
                    webhook: message.plain.as_ref().and_then(|plain| plain.webhook.clone()),
                })
            }),
            is_edited: false,
            edited_at: None,
            pin: None,
            reactions: Vec::new(),
            embeds: Vec::new(),
            plain: self.is_plain().then(Arc::default),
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
            With::Channel { .. } => {
                let body = json!({ "content": &*text, "replyTo": reply_to, "nonce": nonce });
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

    /// `starts`: how it starts for somebody, in a group and in a channel. `Err` with a bot: there's nothing of that.
    fn path(&self, starts: [&str; 3], id: i64, rest: &str) -> Result<String> {
        let start = match self.with {
            With::Person { .. } => starts[0],
            With::Group { .. } => starts[1],
            With::Channel { .. } => starts[2],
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
        if let With::Channel { .. } = &self.with {
            let request = self.chats.0.server.ask(Method::PUT, format!("guild-messages/{id}"));
            request.with(&json!({ "content": text })).done().await?;
            return Ok(edited(id, text, text.into()));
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
        let start = if let With::Group { .. } = &self.with {
            "group-dm-messages"
        } else {
            "update-message"
        };
        let path = format!("{start}/{id}");
        let body = json!({ "content": content, "uploads": uploads_in(text) });
        self.chats.0.server.ask(Method::PUT, path).with(&body).done().await?;
        Ok(edited(id, text, content.into()))
    }

    pub async fn delete(&self, message: i64) -> Result<Change> {
        let path = match self.with {
            With::Bot { .. } => format!("{}/{message}", self.messages()),
            _ => self.path(["messages", "group-dm-messages", "guild-messages"], message, "")?,
        };
        self.chats.0.server.ask(Method::DELETE, path).done().await?;
        Ok(Change::Deleted(message))
    }

    pub async fn react(&self, message: &Message, emoji: &str) -> Result<Change> {
        let of = Self::sealed(message)?;
        let (id, by, epoch) = (of.id, of.by, of.epoch);
        if let With::Channel { .. } = &self.with {
            let path = format!("guild-messages/{id}/reactions");
            let row = self.chats.0.server.post(path, &json!({ "emoji": emoji })).send().await?;
            let ReactionRow { id: reaction, timestamp: at, .. } = row;
            let reaction = Reaction { id: reaction, by: self.me(), emoji: emoji.into(), at };
            return Ok(Change::Reacted { message: id, reaction });
        }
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
            With::Bot { .. } | With::Channel { .. } => return Err(Trouble::Refused),
            With::Group { .. } => server
                .post(format!("group-dm-messages/{id}/reactions"), &json!({ "content": content })),
        };
        let ReactionRow { id: reaction, timestamp: at, .. } = request.send().await?;
        let reaction = Reaction { id: reaction, by: self.me(), emoji, at };
        Ok(Change::Reacted { message: id, reaction })
    }

    pub async fn unreact(&self, message: i64, reaction: i64) -> Result<Change> {
        let path =
            self.path(["dm-reactions", "group-dm-reactions", "guild-reactions"], reaction, "")?;
        self.chats.0.server.ask(Method::DELETE, path).done().await?;
        Ok(Change::Unreacted { message, reaction })
    }

    /// The poll that this is closes after so many seconds: the server says so then, and learns no more of it.
    pub async fn time_poll(&self, message: i64, lasts: i64) -> Result<()> {
        let path = self.path(["polls/dm", "polls/group", "polls/guild"], message, "/timer")?;
        Ok(self.chats.0.server.post(path, &json!({ "duration": lasts })).done().await?)
    }

    /// The same, once its text says that it's closed.
    pub async fn end_poll(&self, message: i64) -> Result<()> {
        let path = self.path(["polls/dm", "polls/group", "polls/guild"], message, "/end")?;
        Ok(self.chats.0.server.post(path, &json!({})).done().await?)
    }

    /// Presses a button of a bot's message, or chooses `values` in it. It's what couldn't be done that's told, in words.
    pub async fn ask_bot(
        &self,
        message: i64,
        part: &str,
        values: Option<&[String]>,
        language: Language,
    ) -> std::result::Result<Outcome, String> {
        let asked = bots::press(&self.chats.0.server, message, part, values).await;
        asked.map_err(|why| bots::failed(&why, language))
    }

    /// None if it isn't a guild's.
    fn channel(&self) -> Option<i64> {
        if let With::Channel { id } = self.with { Some(id) } else { None }
    }

    /// The bots' commands they can use here, as they were when that was last asked.
    pub fn commands(&self) -> Option<Arc<[Command]>> {
        self.chats.0.commands.of(self.channel()?)
    }

    /// Asks for them again, if it wasn't done just now or if `afresh`. None if they don't come, or there are never any.
    pub async fn ask_commands(&self, afresh: bool) -> Option<Arc<[Command]>> {
        let inner = &self.chats.0;
        inner.commands.ask(&inner.server, self.channel()?, afresh).await
    }

    /// Uses one of them. It's what couldn't be done that's told, in words.
    pub async fn run(
        &self,
        entry: &Entry,
        given: &Given,
        language: Language,
    ) -> std::result::Result<Outcome, String> {
        let Some(channel) = self.channel() else { return Ok(Outcome::Done) };
        commands::run(&self.chats.0.server, channel, entry, given, language).await
    }

    /// Likewise one that's for a message or for somebody: on this one.
    pub async fn run_on(
        &self,
        command: i64,
        target: i64,
        language: Language,
    ) -> std::result::Result<Outcome, String> {
        let Some(channel) = self.channel() else { return Ok(Outcome::Done) };
        commands::run_on(&self.chats.0.server, channel, command, target, language).await
    }

    /// What the bot suggests for the one of an entry's options that's being typed.
    pub async fn suggest(&self, entry: &Entry, given: &Given, typed: &str) -> Vec<Suggestion> {
        let Some(channel) = self.channel() else { return Vec::new() };
        commands::suggest(&self.chats.0.server, channel, entry, given, typed).await
    }

    /// What a bot said to them alone isn't wanted any more. The server forgets it by itself, too.
    pub async fn dismiss(&self, message: i64) {
        let _ = bots::dismiss(&self.chats.0.server, message).await;
    }

    /// Who chose what in a poll that didn't say so until it closed. Its `hidden_voters` stay if the server says it goes on.
    pub async fn votes(&self, message: i64) -> Result<Change> {
        #[derive(Deserialize)]
        struct Answer {
            reactions: Vec<ReactionRow>,
            hidden_voters: Option<usize>,
        }
        let With::Channel { .. } = &self.with else { return Err(Trouble::Refused) };
        let path = format!("guild-messages/{message}/reactions");
        let Answer { reactions, hidden_voters } = self.chats.0.server.get(path).send().await?;
        let of = Sealed {
            content: "",
            id: message,
            by: 0,
            epoch: None,
            reply_to: None,
            is_edited: false,
        };
        let reactions = Reader::Plain.reactions(&of, &reactions);
        Ok(Change::Votes { message, reactions, hidden_voters })
    }

    /// Takes an answer that anybody added out of a channel's poll, with its votes.
    pub async fn remove_answer(&self, message: i64, answer: &str) -> Result<Vec<Change>> {
        #[derive(Deserialize)]
        struct Answer {
            removed: Vec<i64>,
        }
        let With::Channel { .. } = &self.with else { return Err(Trouble::Refused) };
        let path = format!("guild-messages/{message}/poll-answers/{answer}");
        let Answer { removed } = self.chats.0.server.ask(Method::DELETE, path).send().await?;
        let gone = |reaction| Change::Unreacted { message, reaction };
        Ok(removed.into_iter().map(gone).collect())
    }

    /// Whether nothing's shown for the links in a channel's message, for everybody.
    pub async fn hide_previews(&self, message: i64, hides: bool) -> Result<Change> {
        #[derive(Deserialize)]
        struct Answer {
            flags: i64,
        }
        let With::Channel { .. } = &self.with else { return Err(Trouble::Refused) };
        let path = format!("guild-messages/{message}/suppress-embeds");
        let request = self.chats.0.server.ask(Method::PUT, path);
        let Answer { flags } = request.with(&json!({ "suppress": hides })).send().await?;
        Ok(Change::Updated { message, what: Box::new(Update::flags(flags)) })
    }

    /// The last pinned first.
    pub async fn pins(&self) -> Result<Vec<Message>> {
        let path = match &self.with {
            With::Person { id, .. } => format!("dm-pins/{id}"),
            With::Group { id } => format!("group-dms/{id}/pins"),
            With::Channel { id } => format!("channels/{id}/pins"),
            With::Bot { .. } => return Err(Trouble::Refused),
        };
        let rows = self.chats.0.server.get(path).send().await?;
        self.open_rows(rows).await
    }

    pub async fn set_pinned(&self, message: i64, is_pinned: bool) -> Result<Change> {
        let method = if is_pinned { Method::PUT } else { Method::DELETE };
        let path =
            self.path(["dm-messages", "group-dm-messages", "guild-messages"], message, "/pin")?;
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
        let path =
            self.path(["dm-messages", "group-dm-messages", "guild-messages"], of.id, "/edits")?;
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
            With::Channel { id } => {
                server.post(format!("channels/{id}/read"), &json!({ "messageId": newest }))
            }
        };
        let Answer { first_unread_id } = request.send().await?;
        Ok(first_unread_id)
    }

    /// Looks at the pages that the links in one of our own lead to, and gives everybody previews of them. None if there's nothing
    /// to show, or if the server does that itself. Those pages' sites learn that somebody looks: not to be done if Settings → Privacy says so.
    pub async fn preview(&self, message: &Message) -> Result<Option<Change>> {
        if self.is_plain() {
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
        let path = self.path(["dm-messages", "group-dm-messages", ""], id, "/link-previews")?;
        let body = json!({ "previews": previews });
        self.chats.0.server.ask(Method::PUT, path).with(&body).done().await?;
        Ok(Some(Change::Embeds { message: id, content, embeds }))
    }
}

fn edited(message: i64, text: &str, content: Arc<str>) -> Change {
    Change::Edited(Box::new(Edit {
        message,
        body: Body::Text(text.into()),
        at: now(),
        is_misplaced: false,
        is_unsigned: false,
        sent_id: None,
        content,
        // The server tells of it by itself.
        update: None,
    }))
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
pub(super) fn odd_answer() -> Trouble {
    Trouble::Server(Failure::odd())
}
