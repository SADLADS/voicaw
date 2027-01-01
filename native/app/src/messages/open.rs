//! A chat that's open: what this device kept of it at once, then what the server has, older ones as they're neared, and
//! what happens to it meanwhile (`hooks/useConversation.js`, `useGroupConversation.js`, `useOfflineChat.js`).

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::channel::oneshot;
use futures::future::{Either, select};
use gpui::{
    AnyElement, AnyView, App, AsyncApp, Context, Entity, EventEmitter, Render, Role, ScrollHandle,
    SharedString, Task, WeakEntity, Window, div, prelude::*, px,
};
use voicaw_client::bots::{Form, Outcome};
use voicaw_client::chat::{
    Attached, Change, Chat, Following, Id, Message, Onward, Outgoing, PAGE, Page, Poll, Reaction,
    Timeline, Trouble, changes, new_id,
};
use voicaw_client::problem::Problem;
use voicaw_client::server::News;

use super::list::{Event, MessageList, ROOM};
use super::new_line::NewLine;
use super::reading::Reading;
use crate::clock::now;
use crate::connection::{Connection, InFront};
use crate::failed::Failed;
use crate::film::Away;
use crate::known::Known;
use crate::look::Looks;
use crate::message_text::Target;
use crate::pictures::keep_sent;
use crate::scroll::{Bar, scrolls};
use crate::toast;
use crate::ui::colour;

/// After something couldn't be asked.
const AGAIN: Duration = Duration::from_secs(5);
/// How long a chat rests before what changed is kept.
const RESTS: Duration = Duration::from_millis(500);

/// How long somebody waits to be brought to a message.
const FINDS_WITHIN: Duration = Duration::from_secs(20);

/// Between looking whether a chat that's just being opened is.
const OPENS: Duration = Duration::from_millis(50);

pub enum Told {
    /// Of this message.
    Pressed(Arc<Message>, Target),
    /// It's to be sent on: where to?
    Forward(Onward),
    /// Whoever runs the server is to be told about it.
    Report(Arc<Message>),
    /// A thread's to be started, from this one or by itself.
    Thread(Option<Arc<Message>>),
    /// Something's on its way.
    Sending,
    /// Something couldn't be sent. It's kept at the end of the chat.
    NotSent(Trouble),
    /// It's marked as read, so less is unread now.
    Read,
    /// The server won't say when a poll that was sent closes.
    NotTimed,
    /// A message somebody wanted to be brought to isn't there.
    NotFound,
    /// Something was pinned, or isn't any more.
    PinsChanged,
    /// A bot asks for more.
    Form(Form),
}

/// What voting is made of.
enum Vote {
    /// This reaction of ours is taken back.
    Gone(i64),
    New(Arc<str>),
}

/// What's done one after the other: a message may be edited right after it was sent.
enum Job {
    /// Whatever may have been missed is asked for.
    Newest,
    Heard(Rc<News>),
}

/// Whose messages are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum From {
    /// None yet.
    Nowhere,
    /// What this device kept, until the server answers.
    Kept,
    Server,
}

/// All of a chat that's here, and whether there's none before it.
type Snapshot = (Vec<Arc<Message>>, bool);

type Words = Box<dyn Fn(&App) -> SharedString>;

pub struct OpenChat {
    chat: Chat,
    known: Rc<dyn Known>,
    timeline: Timeline,
    from: From,
    list: Entity<MessageList>,
    /// What's said when there's nothing in it.
    empty: Words,
    /// What's above the first one, once that's here.
    start: Option<AnyView>,
    /// Of that, while there's nothing else.
    scroll: ScrollHandle,
    problem: Option<Problem>,
    failed: Option<Entity<Failed>>,
    jobs: UnboundedSender<Job>,
    keeps: UnboundedSender<Snapshot>,
    _jobs: Task<()>,
    older: Option<Task<()>>,
    newer: Option<Task<()>>,
    /// What comes next takes the place of all that's here, and whether somebody's brought to its end then.
    anew: Option<bool>,
    /// Somebody's to be brought to a message.
    finding: Option<Task<()>>,
    new_line: NewLine,
    /// Who came to the group and who left, and how much of its log that's from.
    changes: (usize, Vec<Arc<Message>>),
    /// What couldn't be sent, under all of it.
    unsent: Vec<Arc<Message>>,
    _unsent: Task<()>,
    reading: Reading,
    again: Option<Task<()>>,
    /// Being added or taken back: which message's, and which.
    reacting: HashSet<(i64, Arc<str>)>,
    /// The polls something's being changed in.
    polling: HashSet<i64>,
    /// Those that are over, whose votes are asked for.
    revealing: HashSet<i64>,
}

impl EventEmitter<Told> for OpenChat {}

impl OpenChat {
    /// `empty`: what's said when there's nothing in it.
    pub fn new(
        chat: Chat,
        known: Rc<dyn Known>,
        empty: impl Fn(&App) -> SharedString + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let list = cx.new(|cx| MessageList::new(known.clone(), cx));
        cx.subscribe(&list, Self::told_by_list).detach();
        let (jobs, given) = unbounded();
        let (keeps, kept) = unbounded();
        // On its own: what's waiting is kept when the chat's left, too.
        if let Some(following) = chat.follow() {
            let executor = cx.background_executor().clone();
            cx.background_spawn(keep(following, kept, executor)).detach();
        }
        let work = cx.spawn(async move |this, cx| {
            show_kept(&this, cx).await;
            work(this, given, cx).await;
        });
        let connection = Connection::of(cx);
        cx.subscribe(&connection, |this, _, InFront(is_in_front), cx| {
            if *is_in_front {
                this.send_read(cx);
            }
        })
        .detach();
        let mut changes = chat.unsent_changes();
        let unsent = cx.spawn(async move |this, cx| {
            // Fails when the chat's been left.
            while changes.changed().await.is_ok()
                && this.update(cx, |this: &mut Self, cx| this.changed(cx)).is_ok()
            {}
        });
        let this = Self {
            timeline: chat.timeline(),
            chat,
            known,
            from: From::Nowhere,
            list,
            empty: Box::new(empty),
            start: None,
            scroll: ScrollHandle::new(),
            problem: None,
            failed: None,
            jobs,
            keeps,
            _jobs: work,
            older: None,
            newer: None,
            anew: None,
            finding: None,
            new_line: NewLine::default(),
            changes: (0, Vec::new()),
            unsent: Vec::new(),
            _unsent: unsent,
            reading: Reading::default(),
            again: None,
            reacting: HashSet::new(),
            polling: HashSet::new(),
            revealing: HashSet::new(),
        };
        this.ask();
        this
    }

    pub fn set_start(&mut self, start: AnyView, cx: &mut Context<Self>) {
        self.start = Some(start.clone());
        self.list.update(cx, |list, cx| list.set_start(start, cx));
        cx.notify();
    }

    /// Whatever the server tells, of this chat or not, in the order it came.
    pub fn told(&self, news: &Rc<News>) {
        match &**news {
            News::Event { kind, .. } if kind == "presence_snapshot" => self.ask(),
            News::Event { .. } => self.give(Job::Heard(news.clone())),
            News::LoggedOut(_) => {}
        }
    }

    pub fn chat(&self) -> &Chat {
        &self.chat
    }

    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// Only what this device kept is shown: nothing can be written.
    pub fn is_kept(&self) -> bool {
        self.from == From::Kept
    }

    /// Shows which one's being answered.
    pub fn set_answered(&self, message: Option<i64>, cx: &mut App) {
        self.list.update(cx, |list, cx| list.set_answered(message, cx));
    }

    /// Somebody's called something else, looks different, or is blocked or not any more.
    pub fn faces_changed(&mut self, cx: &mut Context<Self>) {
        self.list.update(cx, MessageList::faces_changed);
        if self.from != From::Nowhere {
            self.changed(cx);
        }
    }

    pub fn list(&self) -> &Entity<MessageList> {
        &self.list
    }

    pub fn edit(
        &self,
        message: Arc<Message>,
        text: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        let chat = self.chat.clone();
        let (tell, told) = oneshot::channel();
        let editing = async move {
            let change = chat.edit(&message, &text).await?;
            if let Change::Edited(edit) = &change {
                let _ = tell.send(message.with(edit));
            }
            Ok(change)
        };
        let edited = self.make(editing, cx);
        let chat = self.chat.clone();
        cx.spawn(async move |this, cx| {
            // Fails when it couldn't be edited.
            if let Ok(message) = told.await {
                preview(&chat, &message, &this, cx).await;
            }
        })
        .detach();
        edited
    }

    pub fn delete(&self, message: i64, cx: &mut Context<Self>) -> Task<Result<(), Trouble>> {
        let chat = self.chat.clone();
        self.make(async move { chat.delete(message).await }, cx)
    }

    /// What's shown for its links, for everybody.
    pub fn remove_previews(
        &self,
        message: i64,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        let chat = self.chat.clone();
        self.make(async move { chat.hide_previews(message, true).await }, cx)
    }

    pub fn set_pinned(
        &self,
        message: i64,
        is_pinned: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        let chat = self.chat.clone();
        self.make(async move { chat.set_pinned(message, is_pinned).await }, cx)
    }

    /// Adds that reaction of theirs, or takes it back. A second press before that's done does nothing.
    pub fn react(&mut self, message: i64, emoji: &Arc<str>, cx: &mut Context<Self>) {
        let key = (message, emoji.clone());
        let Some(of) = self.timeline.find(message).filter(|_| !self.is_kept()).cloned() else {
            return;
        };
        if !self.reacting.insert(key.clone()) {
            return;
        }
        let me = self.chat.me();
        let is_mine = |one: &&Reaction| one.by == me && one.emoji == *emoji;
        let mine: Vec<_> = of.reactions.iter().filter(is_mine).map(|one| one.id).collect();
        let chat = self.chat.clone();
        cx.spawn(async move |this, cx| {
            let mut all = Vec::new();
            if mine.is_empty() {
                all.push(chat.react(&of, &key.1).await);
            }
            // Two of their devices may have been as quick as each other.
            for reaction in mine {
                all.push(chat.unreact(message, reaction).await);
            }
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, cx| {
                this.reacting.remove(&key);
                for change in all {
                    match change {
                        Ok(change) => {
                            this.apply(change, cx);
                        }
                        Err(trouble) => {
                            let title = cx.t("chat.reactions.updateFailed");
                            toast::error(title, Problem::chat(&trouble, cx.language()), cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    /// Changes what they reacted to a poll with. One thing at a time: another before that's done does nothing. `failed`: what's
    /// said if it fails.
    fn poll(
        &mut self,
        message: i64,
        failed: &'static str,
        plan: impl FnOnce(&Poll, &Message, i64) -> Vec<Vote>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        let of = self.timeline.find(message).filter(|_| !self.is_kept()).cloned();
        let poll = of.as_ref().and_then(|of| Poll::read(of.body.text()?));
        let (Some(of), Some(poll)) = (of, poll) else { return Task::ready(Ok(())) };
        if !self.polling.insert(message) {
            return Task::ready(Ok(()));
        }
        let plan = plan(&poll.with_added(&of.reactions, of.by, None), &of, self.chat.me());
        let chat = self.chat.clone();
        let (done, is_done) = oneshot::channel();
        cx.spawn(async move |this, cx| {
            let mut result = Ok(());
            for vote in plan {
                let change = match &vote {
                    Vote::Gone(reaction) => chat.unreact(message, *reaction).await,
                    Vote::New(reaction) => chat.react(&of, reaction).await,
                };
                match change {
                    // Fails when the chat's been left. It still goes on.
                    Ok(change) => drop(this.update(cx, |this, cx| {
                        this.apply(change, cx);
                    })),
                    Err(trouble) => {
                        result = Err(trouble);
                        break;
                    }
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.polling.remove(&message);
                if let Err(trouble) = &result {
                    toast::error(cx.t(failed), Problem::chat(trouble, cx.language()), cx);
                }
            });
            let _ = done.send(result);
        })
        .detach();
        cx.spawn(async move |_, _| is_done.await.unwrap_or(Ok(())))
    }

    /// Tells the poll once that's done.
    fn poll_done(&self, message: i64, done: Task<Result<(), Trouble>>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, cx| {
                let done = done.map_err(|why| Problem::chat(&why, cx.language()).text.into());
                this.list.update(cx, |list, cx| list.poll_done(message, &done, cx));
            });
        })
        .detach();
    }

    /// For these answers, and only these.
    fn vote(&mut self, message: i64, chosen: &[String], cx: &mut Context<Self>) {
        let plan = |poll: &Poll, of: &Message, me: i64| {
            let votes = poll.votes(&of.reactions, me, chosen);
            let new = votes.new.iter().map(|id| Vote::New(format!("poll:{id}").into()));
            votes.gone.into_iter().map(Vote::Gone).chain(new).collect()
        };
        let done = self.poll(message, "chat.poll.voteFailed", plan, cx);
        self.poll_done(message, done, cx);
    }

    fn add_answer(&mut self, message: i64, text: &str, cx: &mut Context<Self>) {
        let plan = |poll: &Poll, _: &Message, _: i64| {
            let added = poll.adds(&new_id(), text);
            added.map(|it| Vote::New(it.into())).into_iter().collect()
        };
        let done = self.poll(message, "chat.poll.addAnswerFailed", plan, cx);
        self.poll_done(message, done, cx);
    }

    /// Takes out one that was added, and our votes for it. Nobody can take back what others reacted with: whose poll it is says
    /// that it's gone.
    pub fn remove_answer(
        &mut self,
        message: i64,
        answer: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        if self.chat.is_channel() {
            let (chat, answer) = (self.chat.clone(), answer.to_owned());
            return self.make_all(async move { chat.remove_answer(message, &answer).await }, cx);
        }
        let plan = |poll: &Poll, of: &Message, me: i64| {
            let added = poll.options.iter().find(|one| one.id == answer);
            let Some(added) = added.and_then(|one| one.added.as_ref()) else { return Vec::new() };
            let vote = format!("poll:{answer}");
            let ours = of.reactions.iter().filter(|one| one.by == me && *one.emoji == *vote);
            let mut plan = if added.by == me {
                added.reactions.iter().copied().map(Vote::Gone).collect()
            } else {
                vec![Vote::New(format!("poll:-{answer}").into())]
            };
            plan.extend(ours.map(|one| Vote::Gone(one.id)));
            plan
        };
        self.poll(message, "chat.poll.removeAnswerFailed", plan, cx)
    }

    /// Its text says that it's closed, so it is for everybody at once; then the server tells what came of it.
    pub fn end_poll(&self, message: i64, cx: &mut Context<Self>) -> Task<Result<(), Trouble>> {
        let of = self.timeline.find(message).filter(|_| !self.is_kept()).cloned();
        let poll = of.as_ref().and_then(|of| Poll::read(of.body.text()?));
        let (Some(of), Some(poll)) = (of, poll) else { return Task::ready(Ok(())) };
        let now = now() / 1000;
        if poll.is_over(Some(of.at), now) {
            return Task::ready(Ok(()));
        }
        let edited = self.edit(of, poll.ended(now).text(), cx);
        let chat = self.chat.clone();
        let (done, is_done) = oneshot::channel();
        cx.spawn(async move |_, _| {
            let ended = match edited.await {
                Ok(()) => chat.end_poll(message).await,
                failed => failed,
            };
            let _ = done.send(ended);
        })
        .detach();
        cx.spawn(async move |_, _| is_done.await.unwrap_or(Ok(())))
    }

    fn apply(&mut self, change: Change, cx: &mut Context<Self>) {
        // It may be of one that isn't here.
        if matches!(change, Change::Pinned { .. }) {
            cx.emit(Told::PinsChanged);
        }
        if let (Change::Deleted(id), Some((of, _))) = (&change, self.known.chat()) {
            Away::of(cx).update(cx, |away, cx| away.message_deleted(&of, *id, cx));
        }
        if self.timeline.apply(change) {
            self.changed(cx);
        }
    }

    /// Something that's shown once the server did it. It goes on when nobody waits for it.
    fn make(
        &self,
        making: impl Future<Output = Result<Change, Trouble>> + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        self.make_all(async move { Ok(vec![making.await?]) }, cx)
    }

    fn make_all(
        &self,
        making: impl Future<Output = Result<Vec<Change>, Trouble>> + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        let (done, is_done) = oneshot::channel();
        cx.spawn(async move |this, cx| {
            let made = making.await.map(|changes| {
                // Fails when the chat's been left.
                let _ = this.update(cx, |this, cx| {
                    changes.into_iter().for_each(|change| this.apply(change, cx));
                });
            });
            let _ = done.send(made);
        })
        .detach();
        cx.spawn(async move |_, _| is_done.await.unwrap_or(Ok(())))
    }

    pub fn unsent(&self) -> &[Arc<Message>] {
        &self.unsent
    }

    /// The newest one there is.
    fn newest(&self) -> i64 {
        let newest = self.timeline.highest();
        // Without the server nobody knows what's in it: nothing that's found later passes for one of ours.
        if self.from == From::Server { newest.unwrap_or(0) } else { i64::MAX }
    }

    /// Shows them at once, on their way: each goes once the one before it did. `reply_to`: of what's here.
    pub fn send(&mut self, all: &[(&str, &[Attached], Option<&Message>)], cx: &mut Context<Self>) {
        let newest = self.newest();
        let all = all.iter();
        let all = all.map(|(text, files, to)| self.chat.outgoing(text, files, *to, newest));
        self.send_all(all.collect(), None, cx);
    }

    /// The same for one, where it's said here why it couldn't be sent. It's kept then, as others are.
    pub fn send_poll(
        &mut self,
        poll: &Poll,
        reply_to: Option<&Message>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Trouble>> {
        let one = self.chat.outgoing(&poll.text(), &[], reply_to, self.newest());
        let (tell, told) = oneshot::channel();
        self.send_all(vec![one], Some(tell), cx);
        cx.spawn(async move |_, _| told.await.unwrap_or(Ok(())))
    }

    fn send_all(
        &mut self,
        all: Vec<(Outgoing, Message)>,
        mut tell: Option<oneshot::Sender<Result<(), Trouble>>>,
        cx: &mut Context<Self>,
    ) {
        let mut waiting = Vec::with_capacity(all.len());
        for (one, shown) in all {
            self.timeline.sending(shown);
            waiting.push(one);
        }
        cx.emit(Told::Sending);
        self.changed(cx);
        self.list.update(cx, |list, cx| list.to_end(cx));
        let chat = self.chat.clone();
        // It goes on when the chat's left.
        cx.spawn(async move |this, cx| {
            for one in waiting {
                let nonce = one.nonce().clone();
                let files = one.clone();
                let sent = chat.send_or_keep(one).await;
                if sent.is_ok() {
                    keep_sent(files.uploaded(), cx).await;
                }
                if let Ok(message) = &sent {
                    time_poll(&chat, message, &this, cx);
                    let (chat, message, this) = (chat.clone(), message.clone(), this.clone());
                    // The next one needn't wait for a page.
                    let previews = async move |cx: &mut AsyncApp| {
                        preview(&chat, &message, &this, cx).await;
                    };
                    cx.spawn(previews).detach();
                }
                let _ = this.update(cx, |this, cx| {
                    match sent {
                        Ok(message) => this.timeline.sent(&nonce, message),
                        Err(trouble) => {
                            this.timeline.not_sent(&nonce);
                            match tell.take() {
                                Some(tell) => drop(tell.send(Err(trouble))),
                                None => cx.emit(Told::NotSent(trouble)),
                            }
                        }
                    }
                    this.changed(cx);
                });
            }
        })
        .detach();
    }

    /// One that couldn't be sent, once more or never.
    pub fn unsent_pressed(&mut self, message: &Message, is_retry: bool, cx: &mut Context<Self>) {
        let Id::Unsent(nonce) = &message.id else { return };
        // It may just have arrived after all.
        if let Some(one) = self.chat.take_unsent(nonce).filter(|_| is_retry) {
            self.send_all(vec![one], None, cx);
        }
    }

    fn ask(&self) {
        self.give(Job::Newest);
    }

    fn give(&self, job: Job) {
        // Its reader is there for as long as this is.
        let _ = self.jobs.unbounded_send(job);
    }

    fn told_by_list(&mut self, _: Entity<MessageList>, event: &Event, cx: &mut Context<Self>) {
        match event {
            Event::Pressed(_, Target::Answered(message)) => self.find(*message, cx),
            Event::Pressed(message, Target::Vote(chosen)) => {
                if let Some(id) = message.id.stored() {
                    self.vote(id, chosen, cx);
                }
            }
            Event::Pressed(message, Target::AddAnswer(text)) => {
                if let Some(id) = message.id.stored() {
                    self.add_answer(id, text, cx);
                }
            }
            Event::Pressed(message, Target::Reveal) => {
                if let Some(id) = message.id.stored() {
                    self.reveal(id, cx);
                }
            }
            Event::Pressed(message, Target::Ask(part, values)) => {
                if let Some(id) = message.id.number() {
                    self.ask_bot(id, part.clone(), values.clone(), cx);
                }
            }
            Event::Pressed(message, Target::Dismiss) => {
                if let Some(id) = message.id.number() {
                    self.apply(Change::Deleted(id), cx);
                    let chat = self.chat.clone();
                    cx.spawn(async move |_, _| chat.dismiss(id).await).detach();
                }
            }
            Event::Pressed(message, Target::Retry) => self.unsent_pressed(message, true, cx),
            Event::Pressed(message, Target::Discard) => self.unsent_pressed(message, false, cx),
            Event::Pressed(message, target) => {
                cx.emit(Told::Pressed(message.clone(), target.clone()));
            }
            // They come already.
            Event::NearsStart | Event::NearsEnd if self.finding.is_some() => {}
            Event::NearsEnd => {
                self.newer = Some(cx.spawn(async move |this, cx| newer(&this, cx).await));
            }
            Event::NearsStart => {
                self.older = Some(cx.spawn(async move |this, cx| older(&this, cx).await));
            }
        }
    }

    /// What's here is different.
    fn changed(&mut self, cx: &mut Context<Self>) {
        // What's new comes after all that's here.
        if self.from == From::Server && !self.timeline.has_newer() {
            let messages = self.timeline.messages().iter().map(|message| &**message);
            let is_away = !Connection::of(cx).read(cx).is_in_front();
            self.new_line.changed(messages, self.chat.me(), is_away);
            self.mark_read(cx);
        }
        let new_from = self.new_line.from;
        self.look_who_came();
        self.unsent = self.chat.unsent(self.timeline.messages());
        let can_write = self.from == From::Server;
        self.list.update(cx, |list, cx| {
            list.set_can_write(can_write, cx);
            list.set(&self.timeline, &self.unsent, &self.changes.1, new_from, cx);
        });
        if self.from == From::Server {
            let snapshot = (self.timeline.messages().to_vec(), !self.timeline.has_more);
            // Its reader outlives this.
            let _ = self.keeps.unbounded_send(snapshot);
        }
        cx.notify();
    }

    /// Says whether anybody came or left since.
    fn look_who_came(&mut self) -> bool {
        let Some(group) = self.chat.as_group() else { return false };
        // It only ever grows.
        let is_new = group.changes().len() != self.changes.0;
        if is_new {
            self.changes = (group.changes().len(), changes(group.changes(), self.chat.me()));
        }
        is_new
    }

    /// Whatever's shown is read, once somebody's looking.
    fn mark_read(&mut self, cx: &mut Context<Self>) {
        let me = self.chat.me();
        let others = self.timeline.messages().iter().filter(|message| message.by != me);
        let newest = others.filter_map(|message| message.id.stored()).max();
        // Nothing in a channel may be all that's left of what was unread.
        let is_first = self.chat.is_channel() && self.reading.is_new();
        let nothing = is_first.then(|| self.timeline.highest().unwrap_or(0));
        if newest.or(nothing).is_some_and(|newest| self.reading.wants(newest)) {
            self.send_read(cx);
        }
    }

    /// What's been read, if somebody's looking.
    fn send_read(&mut self, cx: &mut Context<Self>) {
        if !Connection::of(cx).read(cx).is_in_front() {
            return;
        }
        let Some(read) = self.reading.take() else { return };
        let chat = self.chat.clone();
        cx.spawn(async move |this, cx| {
            let marked = chat.mark_read(read.to).await;
            let again = this.update(cx, |this, cx| {
                let Ok(first_unread) = marked else { return this.reading.failed(read) };
                cx.emit(Told::Read);
                if read.is_opening && first_unread.is_some() {
                    this.new_line.opened(first_unread);
                    this.changed(cx);
                }
                false
            });
            if matches!(again, Ok(true)) {
                cx.background_executor().timer(AGAIN).await;
                // Fails when the chat's been left.
                let _ = this.update(cx, Self::send_read);
            }
        })
        .detach();
    }

    /// Brings somebody to a message, as far back as it is.
    pub fn find(&mut self, message: i64, cx: &mut Context<Self>) {
        self.finding = Some(cx.spawn(async move |this, cx| {
            let timer = cx.background_executor().timer(FINDS_WITHIN);
            let looking = Box::pin(find(&this, message, cx));
            let is_found = matches!(select(looking, timer).await, Either::Left((true, _)));
            let _ = this.update(cx, |this, cx| {
                this.finding = None;
                // It may have asked meanwhile.
                this.list.update(cx, |list, cx| list.did_not_come(cx));
                if !is_found {
                    cx.emit(Told::NotFound);
                }
            });
        }));
    }

    fn show_kept(&mut self, page: Page, cx: &mut Context<Self>) {
        self.from = From::Kept;
        self.timeline.older(page.messages, page.has_more);
        self.changed(cx);
    }

    /// The server's newest ones.
    fn came(&mut self, page: Page, cx: &mut Context<Self>) {
        (self.problem, self.failed, self.again) = (None, None, None);
        let anew = self.anew.take();
        if self.from == From::Server && anew.is_none() {
            self.timeline.newest(page.messages, page.has_more);
        } else {
            self.timeline.replace(page.messages, page.has_more);
        }
        self.from = From::Server;
        self.changed(cx);
        if anew == Some(true) {
            self.list.update(cx, |list, cx| list.to_end(cx));
        }
    }

    /// Back from where somebody was brought, to the newest there is.
    pub fn to_present(&mut self) {
        self.anew = Some(true);
        self.ask();
    }

    /// Asks who chose what in a poll that's over, until the server says: its clock may be behind.
    fn reveal(&mut self, message: i64, cx: &mut Context<Self>) {
        const FIRST: Duration = Duration::from_secs(2);
        const LONGEST: Duration = Duration::from_secs(60);
        if !self.revealing.insert(message) {
            return;
        }
        let chat = self.chat.clone();
        cx.spawn(async move |this, cx| {
            let mut wait = FIRST;
            loop {
                let is_done = match chat.votes(message).await {
                    Ok(change) => {
                        let is_said = matches!(change, Change::Votes { hidden_voters: None, .. });
                        // Fails when the chat's been left.
                        let told = this.update(cx, |this, cx| this.apply(change, cx));
                        is_said || told.is_err()
                    }
                    Err(_) => this.upgrade().is_none(),
                };
                if is_done {
                    break;
                }
                cx.background_executor().timer(wait).await;
                wait = (wait * 2).min(LONGEST);
            }
            let _ = this.update(cx, |this, _| this.revealing.remove(&message));
        })
        .detach();
    }

    fn ask_bot(
        &self,
        message: i64,
        part: Arc<str>,
        values: Option<Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        let (chat, language) = (self.chat.clone(), cx.language());
        cx.spawn(async move |this, cx| {
            let asked = chat.ask_bot(message, &part, values.as_deref(), language).await;
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, cx| {
                let done = asked.map(|outcome| {
                    if let Outcome::Form(form) = outcome {
                        cx.emit(Told::Form(form));
                    }
                });
                let done = done.map_err(SharedString::from);
                this.list.update(cx, |list, cx| list.bot_answered(message, &done, cx));
            });
        })
        .detach();
    }

    fn did_not_come(&mut self, trouble: &Trouble, cx: &mut Context<Self>) {
        let is_unreachable = is_unreachable(trouble);
        let problem = Problem::chat(trouble, cx.language());
        if is_unreachable || problem.can_retry {
            let timer = cx.background_executor().timer(AGAIN);
            self.again = Some(cx.spawn(async move |this, cx| {
                timer.await;
                // Fails when the chat's just been left.
                let _ = this.update(cx, |this, _| this.ask());
            }));
        }
        let is_shown = match self.from {
            From::Nowhere => true,
            // It can still be read, unless it's not theirs to read any more.
            From::Kept => !is_unreachable && !problem.can_retry,
            From::Server => false,
        };
        if is_shown {
            let is_not_saved = is_unreachable && self.from == From::Nowhere;
            let problem = if is_not_saved { Problem::not_saved(cx.language()) } else { problem };
            if self.problem.as_ref() != Some(&problem) {
                (self.problem, self.failed) = (Some(problem), None);
                cx.notify();
            }
        }
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        (self.problem, self.failed) = (None, None);
        self.ask();
        cx.notify();
    }

    fn failed(
        &mut self,
        problem: Problem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Failed> {
        let this = cx.weak_entity();
        self.failed
            .get_or_insert_with(|| {
                cx.new(|cx| {
                    Failed::pane(problem, window, cx)
                        .title(cx.t("errors.titles.loadMessages"))
                        .on_retry(move |_, cx| {
                            let _ = this.update(cx, |this, cx| this.retry(cx));
                        })
                })
            })
            .clone()
    }
}

fn is_unreachable(trouble: &Trouble) -> bool {
    matches!(trouble, Trouble::Server(failure) if failure.is_unreachable())
}

/// Before the server's asked: it's there in a moment.
async fn show_kept(this: &WeakEntity<OpenChat>, cx: &mut AsyncApp) {
    let Ok(chat) = this.read_with(cx, |this, _| this.chat.clone()) else { return };
    // What can't be read from the disk comes from the server.
    if let Ok(Some(page)) = chat.kept_page(None).await {
        let _ = this.update(cx, |this, cx| this.show_kept(page, cx));
    }
}

/// Until the chat's left.
async fn work(this: WeakEntity<OpenChat>, mut jobs: UnboundedReceiver<Job>, cx: &mut AsyncApp) {
    while let Some(job) = jobs.next().await {
        let done = match job {
            Job::Newest => newest(&this, cx).await,
            Job::Heard(news) => heard(&this, &news, cx).await,
        };
        let told = this.update(cx, |this, cx| {
            if let Err(trouble) = done {
                this.did_not_come(&trouble, cx);
            }
            if this.from == From::Server && this.look_who_came() {
                this.changed(cx);
            }
        });
        if told.is_err() {
            return;
        }
    }
}

async fn newest(this: &WeakEntity<OpenChat>, cx: &mut AsyncApp) -> Result<(), Trouble> {
    let asked = this.read_with(cx, |this, _| {
        // Somebody's gone up through what's kept: they stay there, so as much is asked for.
        let is_far = this.from == From::Kept && this.timeline.messages().len() > PAGE;
        let until = this.timeline.oldest().filter(|_| is_far);
        (this.chat.clone(), until)
    });
    let Ok((chat, until)) = asked else { return Ok(()) };
    let mut page = chat.page(None).await?;
    while let Some(until) = until
        && page.has_more
        && let Some(first) = page.messages.first().and_then(|message| message.id.stored())
        && first > until
    {
        let mut before = chat.page(Some(first)).await?;
        before.messages.append(&mut page.messages);
        page = before;
    }
    let _ = this.update(cx, |this, cx| this.came(page, cx));
    Ok(())
}

async fn heard(this: &WeakEntity<OpenChat>, news: &News, cx: &mut AsyncApp) -> Result<(), Trouble> {
    let News::Event { kind, body } = news else { return Ok(()) };
    let is_other = this.update(cx, |this, _| {
        let is_other = this.chat.is_other(kind, body);
        if is_other && !this.timeline.has_newer() {
            this.anew = this.anew.or(Some(false));
        }
        is_other && this.anew.is_some()
    });
    if matches!(is_other, Ok(true)) {
        return newest(this, cx).await;
    }
    let heard = this.read_with(cx, |this, _| {
        // The page that's asked for once more has it.
        let is_open = this.from == From::Server;
        Some((this.chat.hear(kind, body, &this.timeline).filter(|_| is_open)?, this.chat.clone()))
    });
    let Ok(Some((heard, chat))) = heard else { return Ok(()) };
    if let Some(change) = chat.open(heard).await? {
        let _ = this.update(cx, |this, cx| {
            this.apply(change, cx);
        });
    }
    Ok(())
}

/// Whether it's there.
async fn find(this: &WeakEntity<OpenChat>, message: i64, cx: &mut AsyncApp) -> bool {
    let mut is_asked = false;
    loop {
        let shown = this.update(cx, |this, cx| {
            let is_shown = this.list.update(cx, |list, cx| list.show(message, cx));
            // Older ones have smaller ids.
            let is_before = this.timeline.oldest().map(|oldest| message < oldest);
            let is_opening = this.from == From::Nowhere;
            let around = this.chat.is_channel().then(|| this.chat.clone());
            (is_shown, is_opening, is_before == Some(true) && this.timeline.has_more, around)
        });
        let shown = match shown {
            Ok((false, false, _, Some(chat))) => {
                if std::mem::replace(&mut is_asked, true) {
                    return false;
                }
                let Ok(Some((page, has_newer))) = chat.page_around(message).await else {
                    return false;
                };
                let _ = this.update(cx, |this, cx| {
                    this.timeline.around(page, has_newer);
                    this.changed(cx);
                });
                continue;
            }
            Ok((is_shown, is_opening, is_before, _)) => Ok((is_shown, is_opening, is_before)),
            Err(gone) => Err(gone),
        };
        match shown {
            Ok((false, true, _)) => cx.background_executor().timer(OPENS).await,
            Ok((false, _, true)) => older(this, cx).await,
            Ok((is_shown, ..)) => return is_shown,
            Err(_) => return false,
        }
    }
}

/// Everybody sees previews of the links in one of our own that's stored, once this device has looked at their pages. It isn't
/// told of when that fails.
async fn preview(chat: &Chat, message: &Message, this: &WeakEntity<OpenChat>, cx: &mut AsyncApp) {
    if !cx.update(|cx| cx.settings().privacy.link_previews) {
        return;
    }
    let Ok(Some(change)) = chat.preview(message).await else { return };
    // Fails when the chat's been left.
    let _ = this.update(cx, |this, cx| {
        this.apply(change, cx);
    });
}

/// If it's a poll, the server tells when it closes, once it knows when. It does close without that.
fn time_poll(chat: &Chat, message: &Message, this: &WeakEntity<OpenChat>, cx: &mut AsyncApp) {
    let poll = message.body.text().and_then(|text| Poll::read(text));
    let lasts = poll.and_then(|poll| poll.lasts);
    let (Some(id), Some(lasts)) = (message.id.stored(), lasts) else { return };
    let (chat, this) = (chat.clone(), this.clone());
    cx.spawn(async move |cx| {
        if chat.time_poll(id, lasts).await.is_err() {
            // Fails when the chat's been left.
            let _ = this.update(cx, |_, cx| cx.emit(Told::NotTimed));
        }
    })
    .detach();
}

async fn older(this: &WeakEntity<OpenChat>, cx: &mut AsyncApp) {
    let asked = |this: &OpenChat| Some((this.chat.clone(), this.timeline.oldest()?, this.from));
    let Ok(Some((chat, before, from))) = this.read_with(cx, |this, _| asked(this)) else { return };
    let page = if from == From::Kept {
        // Nothing before it: that's all that's kept.
        let nothing = || Page { messages: Vec::new(), has_more: false };
        chat.kept_page(Some(before)).await.map(|page| page.unwrap_or_else(nothing))
    } else {
        chat.page(Some(before)).await
    };
    if page.is_err() {
        cx.background_executor().timer(AGAIN).await;
    }
    let _ = this.update(cx, |this, cx| match page {
        // Unless what it goes before isn't the first any more.
        Ok(page) if this.timeline.oldest() == Some(before) && this.from == from => {
            this.timeline.older(page.messages, page.has_more);
            this.changed(cx);
        }
        _ => this.list.update(cx, |list, cx| list.did_not_come(cx)),
    });
}

async fn newer(this: &WeakEntity<OpenChat>, cx: &mut AsyncApp) {
    let asked = |this: &OpenChat| Some((this.chat.clone(), this.timeline.latest()?));
    let Ok(Some((chat, after))) = this.read_with(cx, |this, _| asked(this)) else { return };
    let page = chat.page_after(after).await;
    if page.is_err() {
        cx.background_executor().timer(AGAIN).await;
    }
    let _ = this.update(cx, |this, cx| match page {
        // Unless somebody's been brought elsewhere meanwhile.
        Ok((messages, has_newer))
            if this.timeline.latest() == Some(after) && this.timeline.has_newer() =>
        {
            this.timeline.newer(messages, has_newer);
            this.changed(cx);
        }
        _ => this.list.update(cx, |list, cx| list.did_not_come(cx)),
    });
}

/// At once when the chat's opened, then whenever it rests, and what's left when it's left.
async fn keep(
    mut following: Following,
    mut given: UnboundedReceiver<Snapshot>,
    executor: gpui::BackgroundExecutor,
) {
    // Without room on the disk there's no copy, but the app works on.
    if let Some((messages, is_all)) = given.next().await {
        let _ = following.save(messages, is_all).await;
    }
    while let Some(mut snapshot) = given.next().await {
        let rests = || Box::pin(executor.timer(RESTS));
        while let Either::Left((Some(newer), _)) = select(given.next(), rests()).await {
            snapshot = newer;
        }
        let (messages, is_all) = snapshot;
        let _ = following.save(messages, is_all).await;
    }
}

impl OpenChat {
    /// Nothing's been said in it.
    fn nothing(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let words = div()
            .id("empty")
            .role(Role::Paragraph)
            .px(px(20.))
            .text_color(colour(cx.colours().fg_muted))
            .child((self.empty)(cx));
        let Some(start) = &self.start else { return words.py(px(16.)).into_any_element() };
        // At the bottom, where the first message will be.
        let inside = div()
            .id("inside")
            .pt(ROOM.0)
            .pb(ROOM.1)
            .child(start.clone())
            .child(words.px(px(16.)).pt(px(4.)).pb(px(8.)));
        let inside = scrolls("messages", &self.scroll, Bar::Page, inside, window, cx);
        div().size_full().flex().flex_col().justify_end().child(inside).into_any_element()
    }
}

impl Render for OpenChat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.is_window_active() {
            self.new_line.is_seen();
        }
        let inside = if let Some(problem) = self.problem.clone() {
            self.failed(problem, window, cx).into_any_element()
        } else if self.from == From::Nowhere {
            div().into_any_element()
        } else if self.timeline.messages().is_empty()
            && self.timeline.private().is_empty()
            && self.changes.1.is_empty()
            && self.unsent.is_empty()
        {
            self.nothing(window, cx)
        } else {
            self.list.clone().into_any_element()
        };
        div().size_full().flex().flex_col().child(inside)
    }
}
