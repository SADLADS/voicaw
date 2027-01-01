//! Whoever's logged in and what the app knows for them: who there is, their chats, the emoji they use and the words
//! they taught it (`Layout.jsx`). It follows the news, and is gone when they log out.

mod guilds;

use std::cell::{Ref, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::channel::oneshot;
use gpui::{App, AppContext, Context, Entity, EventEmitter, Global, ImageSource, Pixels, Task};
use tokio::sync::mpsc::UnboundedReceiver;
use voicaw_client::account::Account;
use voicaw_client::calls::{Calls, Order};
use voicaw_client::chat::{Chats, Trouble};
use voicaw_client::device;
use voicaw_client::directory::{After, Directory, List};
use voicaw_client::emoji::Used;
use voicaw_client::gifs::Gifs;
use voicaw_client::last::Last;
use voicaw_client::member::Member;
use voicaw_client::pages::Route;
use voicaw_client::permissions::ChannelType;
use voicaw_client::problem::Problem;
use voicaw_client::reading::Reading;
use voicaw_client::server::{Failure, News, Server};
use voicaw_client::spelling::OwnWords;

use crate::calling::Calling;
use crate::clock::now;
use crate::connection::{Connection, InFront};
use crate::film::Away;
use crate::look::Looks;
use crate::menu::Picked;
use crate::pages::Pages;
use crate::pictures::{Small, forget_small, small};
use crate::session::Sessions;
use crate::soundboard::Soundboard;
use crate::spelling::Spelling;
use crate::watch_party::WatchParty;
use guilds::Guilded;

/// The longest it's slept until somebody's to be heard again: the computer may have been asleep meanwhile.
const LONGEST: Duration = Duration::from_secs(60);

/// What needs what's kept on this device.
#[derive(Clone)]
pub struct Opened {
    pub chats: Chats,
    pub used: Used,
    pub gifs: Gifs,
    words: OwnWords,
    last: Arc<Last>,
    pub reading: Arc<Reading>,
    calls: Calls,
}

/// And what its calls order.
type WithOrders = (Opened, UnboundedReceiver<Order>);

impl Opened {
    /// Waits for the disk. `copies`: whether what's said is kept, and can be searched.
    fn open(member: &Member, server: &Server, copies: (bool, bool)) -> Result<WithOrders, Trouble> {
        // Nothing can be kept, or they've logged out already.
        let nowhere =
            || Trouble::Device(device::Trouble::Files(std::io::ErrorKind::NotFound.into()));
        let device = member.device().ok_or_else(nowhere)?;
        let session = member.who().ok_or_else(nowhere)?.session;
        let chats = Chats::new(server, &session, device, copies)?;
        let (calls, orders) = Calls::new(&chats, device, &session)?;
        let opened = Self {
            chats,
            calls,
            used: Used::new(server, &session).map_err(|_| Trouble::NoKeys)?,
            gifs: Gifs::new(server),
            words: OwnWords::new(server, &session).map_err(|_| Trouble::NoKeys)?,
            last: Arc::new(Last::open(device, server.place(), &session)),
            reading: Arc::new(Reading::open(device, server.place(), &session)),
        };
        Ok((opened, orders))
    }
}

/// To be observed. It also gives the news on, once it's taken them itself.
pub struct Home {
    /// Shared with whatever has to know who somebody is while it can't ask this: it only ever reads it.
    directory: Rc<RefCell<Directory>>,
    guilds: Guilded,
    opened: Option<Opened>,
    calling: Option<Entity<Calling>>,
    soundboard: Option<Entity<Soundboard>>,
    watch_party: Option<Entity<WatchParty>>,
    /// Why there's no list of people.
    trouble: Option<Trouble>,
    /// The lists that are asked for just now, and whether they have to be again after that.
    asking: HashMap<List, bool>,
    looks: Option<Task<()>>,
    /// Groups whose names couldn't be had, until they're asked for again.
    unnamed: HashSet<String>,
    /// The page that's open, if it may have to give way once there are the lists: it's where they last were, which may be
    /// gone, or they were nowhere yet.
    unsure: Option<Route>,
    /// Until the next mute runs out.
    unmuting: Option<(i64, Task<()>)>,
}

impl EventEmitter<Rc<News>> for Home {}

struct Shared(Option<Entity<Home>>);
impl Global for Shared {}

impl Home {
    /// Nobody's while nobody's logged in.
    pub fn of(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<Shared>()?.0.clone()
    }

    /// Somebody's in. `write` is given what has to wait for the disk, in the order it's to be done.
    pub fn start(
        account: &Account,
        server: &Server,
        write: impl FnOnce(Box<dyn FnOnce(&Member) + Send>),
        cx: &mut App,
    ) {
        let (tell, told) = oneshot::channel();
        let (server, privacy) = (server.clone(), &cx.settings().privacy);
        let copies = (privacy.offline_copy, privacy.search_copy);
        write(Box::new(move |member| {
            // Nobody waits for it any more if they've logged out.
            let _ = tell.send(Opened::open(member, &server, copies));
        }));
        let pages = Pages::of(cx);
        let home = cx.new(|cx| {
            cx.observe(&pages, |this: &mut Self, pages, cx| {
                this.turned(pages.read(cx).now().cloned(), cx);
            })
            .detach();
            let connection = Connection::of(cx);
            cx.subscribe(&connection, |this, _, InFront(is_in_front), cx| {
                this.directory.borrow_mut().set_in_front(*is_in_front);
                this.guilds.set_in_front(*is_in_front);
                this.changed(cx);
            })
            .detach();
            let is_in_front = connection.read(cx).is_in_front();
            let mut directory = Directory::new(account.id);
            directory.set_in_front(is_in_front);
            let guilds = Guilded::new(account.id);
            guilds.set_in_front(is_in_front);
            cx.spawn(async move |this, cx| {
                if let Ok(opened) = told.await {
                    let _ = this.update(cx, |this, cx| this.opened(opened, cx));
                }
            })
            .detach();
            Self {
                directory: Rc::new(RefCell::new(directory)),
                guilds,
                opened: None,
                calling: None,
                soundboard: None,
                watch_party: None,
                trouble: None,
                asking: HashMap::new(),
                looks: None,
                unnamed: HashSet::new(),
                unsure: None,
                unmuting: None,
            }
        });
        cx.set_global(Shared(Some(home)));
    }

    /// They've logged out. What's kept of their chats on this device is forgotten by `write`.
    pub fn end(server: &Server, write: impl FnOnce(Box<dyn FnOnce(&Member) + Send>), cx: &mut App) {
        let Some(home) = Self::of(cx) else { return };
        cx.set_global(Shared(None));
        let (opened, server) = (home.read(cx).opened.clone(), server.clone());
        write(Box::new(move |member| {
            let opened = opened.map_or_else(
                || Opened::open(member, &server, (false, false)).map(|(it, _)| it),
                Ok,
            );
            // A broken disk: there's nothing more to be done.
            let _ = opened.map(|it| (it.chats.forget(), it.last.end(), it.reading.end()));
        }));
        Spelling::shared(cx).update(cx, |spelling, cx| spelling.set_words(None, cx));
        forget_small(cx);
    }

    fn opened(&mut self, opened: Result<WithOrders, Trouble>, cx: &mut Context<Self>) {
        // They've logged out meanwhile.
        if Self::of(cx).is_none_or(|home| home != cx.entity()) {
            return;
        }
        let last = opened.as_ref().ok().and_then(|(opened, _)| opened.last.chat());
        let first = last.unwrap_or(Route::Friends);
        self.unsure = Some(first.clone());
        match opened {
            Ok((opened, orders)) => {
                let calling = Calling::new(opened.calls.clone(), orders, cx);
                self.soundboard = Some(Soundboard::new(&cx.entity(), calling.clone(), cx));
                self.watch_party = Some(WatchParty::new(&cx.entity(), calling.clone(), cx));
                self.calling = Some(calling);
                let words = Some(opened.words.clone());
                Spelling::shared(cx).update(cx, |spelling, cx| spelling.set_words(words, cx));
                self.opened = Some(opened);
                List::ALL.into_iter().for_each(|list| self.ask(list, cx));
                self.ask_guilds(cx);
            }
            Err(trouble) => self.trouble = Some(trouble),
        }
        Pages::of(cx).update(cx, |pages, cx| pages.start(first, cx));
        cx.notify();
    }

    /// Another page is open.
    fn turned(&mut self, now: Option<Route>, cx: &mut Context<Self>) {
        if self.unsure != now {
            self.unsure = None;
        }
        if let (Some(now), Some(opened)) = (&now, &self.opened) {
            opened.last.turn(now);
            Self::keep_last(opened, cx);
        }
        self.directory.borrow_mut().open(now);
        self.enter_guild(cx);
        self.tell_open(cx);
        cx.notify();
    }

    /// Nobody's told of what's written in the chat that's open while they look.
    fn tell_open(&self, cx: &mut Context<Self>) {
        let now = Pages::of(cx).read(cx).now().cloned();
        let (mut chat, mut beside) = (now.as_ref().and_then(|route| self.chat_of(route)), None);
        let (mut channel, mut thread, mut is_only_thread) = (None, None, false);
        if let Some(Route::Guild { channel: of, thread: open, is_full, .. }) = now
            && chat.is_some()
        {
            (channel, thread, is_only_thread) = (of, open, is_full);
            if open.is_some() {
                beside = chat;
                chat = of.filter(|_| !is_full).map(|of| format!("channel-{of}"));
            }
        }
        self.guilds.open(channel, thread, is_only_thread);
        Connection::of(cx).update(cx, |connection, _| connection.set_chat(chat, beside));
    }

    fn keep_last(Opened { last, .. }: &Opened, cx: &mut Context<Self>) {
        let last = last.clone();
        // Without room on the disk, the app starts where it did before.
        cx.background_spawn(async move { drop(last.keep()) }).detach();
    }

    /// To the direct messages, where they were left.
    pub fn go_to_direct(&mut self, cx: &mut Context<Self>) {
        let last = self.opened.as_ref().and_then(|opened| opened.last.direct());
        let route = last.unwrap_or_else(|| self.directory().first());
        self.unsure = Some(route.clone()).filter(|route| *route != Route::Friends);
        Pages::of(cx).update(cx, |pages, cx| pages.go(route, cx));
        self.settle(cx);
    }

    /// Leaves the page that's open if it turns out that it isn't there any more, or that there's a better one to start on.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let directory = self.directory();
        let is_gone = match &self.unsure {
            Some(Route::Friends) => true,
            Some(Route::Group(id)) => directory.has(List::Groups) && directory.group(id).is_none(),
            Some(Route::Bot(id)) => directory.has(List::Bots) && directory.bot(*id).is_none(),
            Some(Route::Guild { guild, .. }) => self.is_guild_gone(*guild),
            _ => false,
        };
        // Where to go instead is only known once there are people.
        let is_known = is_gone && directory.has(List::People);
        drop(directory);
        if is_known && let Some(route) = self.unsure.take() {
            self.leave(&route, cx);
        }
    }

    /// Not to be held on to.
    pub fn directory(&self) -> Ref<'_, Directory> {
        self.directory.borrow()
    }

    pub(crate) fn shared_directory(&self) -> Rc<RefCell<Directory>> {
        self.directory.clone()
    }

    /// How the server knows the chat that's open there. None if there's none.
    pub fn chat_of(&self, route: &Route) -> Option<String> {
        match route {
            Route::Direct(person) => Some(person.to_string()),
            Route::Notes => Some(self.directory().me().to_string()),
            Route::Group(id) => Some(format!("group-{id}")),
            Route::Bot(id) => Some(format!("bot-dm-{id}")),
            // Only what's written there: other channels tell of what happens in them.
            Route::Guild { guild, channel: Some(channel), thread, has_chat, .. } => {
                let guilds = self.guilds();
                let open = guilds.layout(*guild)?.channel(*channel)?;
                let id = thread.unwrap_or(*channel);
                let is_written_in = match open.kind {
                    ChannelType::Text => true,
                    ChannelType::Voice => *has_chat,
                    _ => false,
                };
                (is_written_in && !open.nsfw).then(|| format!("channel-{id}"))
            }
            Route::Friends | Route::Guild { .. } | Route::Settings => None,
        }
    }

    /// The window's out of sight, or closed.
    pub fn save_now(&self) {
        if let Some(opened) = &self.opened {
            opened.used.save_now();
        }
    }

    /// None for a moment after logging in, or if there's [`Self::trouble`].
    pub fn chats(&self) -> Option<&Opened> {
        self.opened.as_ref()
    }

    /// There's one as soon as there are [`Self::chats`].
    pub fn soundboard(&self) -> Option<&Entity<Soundboard>> {
        self.soundboard.as_ref()
    }

    /// As long as there's one.
    pub fn watch_party(&self) -> Option<&Entity<WatchParty>> {
        self.watch_party.as_ref()
    }

    pub fn calling(&self) -> Option<&Entity<Calling>> {
        self.calling.as_ref()
    }

    /// Why nobody's there.
    pub fn trouble(&self) -> Option<&Trouble> {
        self.trouble.as_ref()
    }

    /// Somebody wants the people again.
    pub fn try_again(&mut self, cx: &mut Context<Self>) {
        self.ask(List::People, cx);
    }

    /// What the server answered to a change, say.
    pub fn change(&mut self, change: impl FnOnce(&mut Directory), cx: &mut Context<Self>) {
        change(&mut self.directory.borrow_mut());
        self.changed(cx);
    }

    /// Asks the server for a change, and then takes what it answered.
    pub fn change_there<T: 'static, F: Future<Output = Result<T, Failure>> + 'static>(
        ask: impl FnOnce(Server) -> F,
        take: impl FnOnce(&mut Directory, T) + 'static,
        cx: &mut App,
    ) -> Picked {
        Self::ask_there(ask, |home, answer, cx| home.change(|it| take(it, answer), cx), cx)
    }

    /// Asks it for something, and `then` does something with what it answered.
    pub fn ask_there<T: 'static, F: Future<Output = Result<T, Failure>> + 'static>(
        ask: impl FnOnce(Server) -> F,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut App,
    ) -> Picked {
        let server = Sessions::of(cx).read(cx).server().cloned();
        let (Some(home), Some(server)) = (Self::of(cx), server) else {
            return Task::ready(Ok(()));
        };
        let asking = ask(server);
        cx.spawn(async move |cx| {
            let answer = asking.await;
            cx.update(|cx| match answer {
                Ok(answer) => {
                    home.update(cx, |home, cx| then(home, answer, cx));
                    Ok(())
                }
                Err(failure) => Err(Problem::server(&failure, cx.language()).text.into()),
            })
        })
    }

    /// Does something with this device's chats, and `then` something with what comes of it.
    pub fn change_chats<T: 'static, F: Future<Output = Result<T, Trouble>> + 'static>(
        does: impl FnOnce(Chats) -> F,
        then: impl FnOnce(T, &mut App) + 'static,
        cx: &mut App,
    ) -> Picked {
        let opened = Self::of(cx).and_then(|home| home.read(cx).opened.clone());
        let Some(Opened { chats, .. }) = opened else { return Task::ready(Ok(())) };
        let doing = does(chats);
        cx.spawn(async move |cx| {
            let done = doing.await;
            cx.update(|cx| match done {
                Ok(done) => {
                    then(done, cx);
                    Ok(())
                }
                Err(trouble) => Err(Problem::chat(&trouble, cx.language()).text.into()),
            })
        })
    }

    /// We aren't in it any more.
    pub fn left(&mut self, group: &str, cx: &mut Context<Self>) {
        let gone = self.directory.borrow_mut().left(group);
        self.gone(gone, cx);
        self.changed(cx);
    }

    /// A conversation with a bot was deleted.
    pub fn deleted(&mut self, conversation: i64, cx: &mut Context<Self>) {
        let gone = self.directory.borrow_mut().forget_bot(conversation);
        self.gone(gone, cx);
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        // It may only be known now what's open.
        self.tell_open(cx);
        self.read_looks(cx);
        self.wait_for_unmuted(cx);
        cx.notify();
    }

    fn ask(&mut self, list: List, cx: &mut Context<Self>) {
        // All of them are once they can be.
        let Some(Opened { chats, .. }) = self.opened.clone() else { return };
        if let Some(is_again) = self.asking.get_mut(&list) {
            *is_again = true;
            return;
        }
        self.asking.insert(list, false);
        cx.spawn(async move |this, cx| {
            let answer = list.ask(&chats).await;
            let _ = this.update(cx, |this, cx| {
                let is_again = this.asking.remove(&list) == Some(true);
                match answer {
                    Ok((answer, kept)) => {
                        this.directory.borrow_mut().take(list, &answer, kept);
                        match list {
                            List::People => this.trouble = None,
                            List::Groups => this.unnamed.clear(),
                            _ => {}
                        }
                    }
                    // The rest are asked for again with the next connection.
                    Err(trouble) if list == List::People => this.trouble = Some(trouble),
                    Err(_) => {}
                }
                this.settle(cx);
                this.changed(cx);
                if is_again {
                    this.ask(list, cx);
                }
            });
        })
        .detach();
    }

    pub fn hear(&mut self, news: &Rc<News>, cx: &mut Context<Self>) {
        Away::of(cx).update(cx, |away, cx| away.hear(news, cx));
        let after = self.directory.borrow_mut().hear(news);
        for after in after {
            match after {
                After::Ask(list) => self.ask(list, cx),
                After::OpenGroup(group) => self.open_group(group, cx),
                After::Gone(route) => self.gone(route, cx),
            }
        }
        self.hear_guilds(news, cx);
        if let Some(opened) = &self.opened {
            opened.used.hear(news);
            opened.words.hear(news);
            opened.calls.hear(news);
        }
        cx.emit(news.clone());
        self.changed(cx);
    }

    fn open_group(&mut self, group: String, cx: &mut Context<Self>) {
        let Some(Opened { chats, .. }) = self.opened.clone() else { return };
        self.unnamed.remove(&group);
        cx.spawn(async move |this, cx| {
            // It's tried again when it's looked at.
            let _ = chats.open_group(&group).await;
            let _ = this.update(cx, |this, cx| this.changed(cx));
        })
        .detach();
    }

    fn gone(&mut self, route: Route, cx: &mut Context<Self>) {
        if let (Route::Group(group), Some(Opened { chats, .. })) = (&route, self.opened.clone()) {
            let group = group.clone();
            let forget = async move { drop(chats.forget_group(&group).await) };
            cx.background_spawn(forget).detach();
        }
        if matches!(route, Route::Bot(_)) {
            Away::of(cx).update(cx, |away, cx| away.chat_deleted(route.clone(), cx));
        }
        self.leave(&route, cx);
    }

    /// Nobody's to be there any more, or to come back to it.
    fn leave(&self, route: &Route, cx: &mut Context<Self>) {
        if let Some(opened) = &self.opened {
            opened.last.forget(route);
            Self::keep_last(opened, cx);
        }
        let first = self.directory().first();
        // Whichever of a guild's channels it is.
        let is_there = |now: &Route| match (now, route) {
            (Route::Guild { guild: now, .. }, Route::Guild { guild, .. }) => now == guild,
            _ => now == route,
        };
        Pages::of(cx).update(cx, |pages, cx| {
            if pages.now().is_some_and(is_there) {
                pages.replace(first, cx);
            }
        });
    }

    /// The groups' names and pictures, one group after the other.
    fn read_looks(&mut self, cx: &mut Context<Self>) {
        let Some(Opened { chats, .. }) = self.opened.clone() else { return };
        if self.looks.is_some() {
            return;
        }
        let next = self.directory().unread_looks();
        let Some(group) = next.into_iter().find(|group| !self.unnamed.contains(&group.id)) else {
            return;
        };
        self.looks = Some(cx.spawn(async move |this, cx| {
            let look = chats.group_look(&group).await;
            let _ = this.update(cx, |this, cx| {
                this.looks = None;
                match look {
                    Ok(look) => this.directory.borrow_mut().set_look(&group, look),
                    Err(_) => drop(this.unnamed.insert(group.id)),
                }
                this.changed(cx);
            });
        }));
    }

    fn wait_for_unmuted(&mut self, cx: &mut Context<Self>) {
        let at = now() / 1000;
        let mutes = [self.directory().next_unmuted(at), self.guilds().next_unmuted(at)];
        let next = mutes.into_iter().flatten().min();
        if next == self.unmuting.as_ref().map(|(at, _)| *at) {
            return;
        }
        self.unmuting = next.map(|at| {
            let waiting = cx.spawn(async move |this, cx| {
                loop {
                    let left = at.saturating_mul(1000).saturating_sub(now());
                    let Ok(left) = u64::try_from(left) else { break };
                    // A little after, to be past it.
                    let left = Duration::from_millis(left.saturating_add(10));
                    cx.background_executor().timer(left.min(LONGEST)).await;
                }
                let _ = this.update(cx, |this, cx| this.changed(cx));
            });
            (at, waiting)
        });
    }

    /// Somebody's own picture, `side` across. None if they have none, or it isn't known yet where they are.
    pub fn picture(&self, person: i64, side: Pixels, store: &str) -> Option<ImageSource> {
        picture_of(&self.directory(), person, side, store)
    }

    pub fn group_picture(&self, group: &str, side: Pixels) -> Option<ImageSource> {
        let picture = self.directory().group_picture(group)?.clone();
        let chats = self.opened.as_ref()?.chats.clone();
        Some(small(Small::Group(chats, group.to_owned(), picture), side))
    }
}

/// As [`Home::picture`].
pub fn picture_of(
    directory: &Directory,
    person: i64,
    side: Pixels,
    store: &str,
) -> Option<ImageSource> {
    let profile = directory.profile(person)?;
    if profile.deleted_at.is_some() {
        return Some(small(Small::Nobody, side));
    }
    let picture = profile.avatar.as_ref().filter(|_| !store.is_empty())?;
    let address = format!("{store}/profile-pics/{person}/{picture}.webp");
    Some(small(Small::Stored(address), side))
}
