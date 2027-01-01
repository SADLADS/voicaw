//! The guilds whoever's logged in is in (`hooks/useGuildList.js`): asked for, following the news, and which channel one opens
//! at (`GuildView.jsx`).

use std::cell::{Ref, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Task};
use serde_json::Value;
use voicaw_client::guilds::rail::Item;
use voicaw_client::guilds::{
    After, Goes, Guilds, List, Moving, ask_guild, ask_members, ask_viewers, save_move, save_rail,
};
use voicaw_client::pages::Route;
use voicaw_client::permissions::ChannelType;
use voicaw_client::server::{Failure, News};

use super::Home;
use crate::pages::Pages;
use crate::session::Sessions;

/// For all the messages that come at about the same time.
const SOON: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Asked {
    List(List),
    /// What's in one.
    Guild(i64),
    Members(i64),
    /// Who sees a guild's channel.
    Viewers(i64, i64),
}

pub(super) struct Guilded {
    guilds: Rc<RefCell<Guilds>>,
    /// What's asked for just now, and whether it has to be again after that.
    asking: HashMap<Asked, bool>,
    /// By list: what's to be asked in a moment.
    soon: HashMap<List, Task<()>>,
    /// A channel that isn't in its guild, as the server's just said again.
    missing: Option<i64>,
    /// Why what's in a guild couldn't be had.
    trouble: Option<(i64, Failure)>,
    /// All of them have been asked for, as a channel wasn't known.
    has_sought: bool,
}

impl Guilded {
    pub(super) fn new(me: i64) -> Self {
        let guilds = Rc::new(RefCell::new(Guilds::new(me)));
        let (asking, soon) = (HashMap::new(), HashMap::new());
        Self { guilds, asking, soon, missing: None, trouble: None, has_sought: false }
    }
}

impl Guilded {
    pub(super) fn set_in_front(&self, is_in_front: bool) {
        self.guilds.borrow_mut().set_in_front(is_in_front);
    }

    /// What's open now: as `Guilds::open`.
    pub(super) fn open(&self, channel: Option<i64>, thread: Option<i64>, is_full: bool) {
        self.guilds.borrow_mut().open(channel, thread, is_full);
    }
}

impl Home {
    /// Not to be held on to.
    pub fn guilds(&self) -> Ref<'_, Guilds> {
        self.guilds.guilds.borrow()
    }

    pub(crate) fn shared_guilds(&self) -> Rc<RefCell<Guilds>> {
        self.guilds.guilds.clone()
    }

    /// Why it isn't known what's in it.
    pub fn guild_trouble(&self, guild: i64) -> Option<&Failure> {
        self.guilds.trouble.as_ref().filter(|(of, _)| *of == guild).map(|(_, why)| why)
    }

    /// What the server said of a guild that's just been made, joined or changed.
    pub fn put_guild(&mut self, said: &Value, cx: &mut Context<Self>) {
        let after = self.guilds.guilds.borrow_mut().put(said);
        self.do_after(after, cx);
        self.enter_guild(cx);
        self.changed(cx);
    }

    /// Something else that it answered to a change.
    pub fn change_guilds(&mut self, change: impl FnOnce(&mut Guilds), cx: &mut Context<Self>) {
        change(&mut self.guilds.guilds.borrow_mut());
        self.changed(cx);
    }

    /// They aren't in it any more.
    pub fn left_guild(&mut self, guild: i64, cx: &mut Context<Self>) {
        self.guilds.guilds.borrow_mut().remove(guild);
        self.gone(Route::guild(guild, None), cx);
        self.changed(cx);
    }

    /// In another order or other folders, at once. If the server won't have it, it's as it was.
    pub fn set_rail(&mut self, items: &[Item], cx: &mut Context<Self>) {
        let (order, folders) = self.guilds.guilds.borrow_mut().set_rail(items);
        self.changed(cx);
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        cx.spawn(async move |this, cx| {
            if save_rail(&server, &order, &folders).await.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.ask_for(Asked::List(List::Guilds), cx);
                    this.ask_for(Asked::List(List::Folders), cx);
                });
            }
        })
        .detach();
    }

    /// What was dragged in the list of a guild's channels.
    pub fn move_there(&mut self, guild: i64, what: Moving, goes: Goes, cx: &mut Context<Self>) {
        if !self.guilds.guilds.borrow_mut().shift(guild, what, &goes) {
            return;
        }
        self.changed(cx);
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        cx.spawn(async move |this, cx| {
            if save_move(&server, guild, what, goes).await.is_err() {
                // Back to where it is.
                let _ = this.update(cx, |this, cx| this.ask_for(Asked::Guild(guild), cx));
            }
        })
        .detach();
    }

    pub(super) fn ask_guilds(&mut self, cx: &mut Context<Self>) {
        List::ALL.into_iter().for_each(|list| self.ask_for(Asked::List(list), cx));
    }

    fn ask_for(&mut self, what: Asked, cx: &mut Context<Self>) {
        // All of them are once they can be.
        if self.opened.is_none() {
            return;
        }
        if let Some(is_again) = self.guilds.asking.get_mut(&what) {
            *is_again = true;
            return;
        }
        self.guilds.asking.insert(what, false);
        cx.spawn(async move |this, cx| {
            // Not before: what's heard comes from the session itself.
            let server = cx.update(|cx| Sessions::of(cx).read(cx).server().cloned());
            // They've logged out.
            let Some(server) = server else { return };
            let answer = match what {
                Asked::List(list) => list.ask(&server).await,
                Asked::Guild(guild) => ask_guild(&server, guild).await,
                Asked::Members(guild) => ask_members(&server, guild).await,
                Asked::Viewers(_, channel) => ask_viewers(&server, channel).await,
            };
            let _ = this.update(cx, |this, cx| {
                let is_again = this.guilds.asking.remove(&what) == Some(true);
                let mut after = Vec::new();
                let guilds = this.guilds.guilds.clone();
                let mut guilds = guilds.borrow_mut();
                match (what, answer) {
                    (Asked::List(list), Ok(answer)) => guilds.take(list, &answer),
                    (Asked::Guild(_), Ok(answer)) => {
                        this.guilds.trouble = None;
                        after = guilds.put(&answer);
                    }
                    (Asked::Guild(guild), Err(why)) => this.guilds.trouble = Some((guild, why)),
                    (Asked::Members(guild), Ok(answer)) => {
                        let mut directory = this.directory.borrow_mut();
                        answer.as_array().into_iter().flatten().for_each(|it| directory.meet(it));
                        guilds.take_members(guild, &answer);
                    }
                    (Asked::Viewers(guild, channel), Ok(answer)) => {
                        guilds.take_viewers(guild, channel, &answer);
                    }
                    (Asked::List(List::Folders), Err(_)) => guilds.without_folders(),
                    // It's asked for again with the next connection.
                    (_, Err(_)) => {}
                }
                drop(guilds);
                this.do_after(after, cx);
                // One that can't be had isn't asked for over and over.
                if let (Asked::Guild(guild), Some((at, channel))) = (what, this.guild_open(cx))
                    && guild == at
                    && this.guilds().layout(guild).is_some()
                {
                    this.guilds.missing = channel;
                    this.enter_guild(cx);
                }
                // With a new connection, what couldn't be had before is asked for as well.
                if what == Asked::List(List::Guilds) {
                    this.enter_guild(cx);
                }
                this.settle(cx);
                this.changed(cx);
                if is_again {
                    this.ask_for(what, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn hear_guilds(&mut self, news: &Rc<News>, cx: &mut Context<Self>) {
        let after = self.guilds.guilds.borrow_mut().hear(news);
        self.do_after(after, cx);
        // It may be the open one's channels that are others now.
        if matches!(&**news, News::Event { kind, .. } if kind == "guild_update") {
            self.enter_guild(cx);
        }
    }

    fn do_after(&mut self, after: Vec<After>, cx: &mut Context<Self>) {
        for after in after {
            match after {
                After::Ask(list) => self.ask_for(Asked::List(list), cx),
                After::AskGuild(guild) => self.ask_for(Asked::Guild(guild), cx),
                After::AskMembers(guild) => self.ask_for(Asked::Members(guild), cx),
                After::AskViewers(guild, channel) => {
                    self.ask_for(Asked::Viewers(guild, channel), cx);
                }
                After::AskSoon(list) => {
                    let waiting = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(SOON).await;
                        let _ = this.update(cx, |this, cx| {
                            this.guilds.soon.remove(&list);
                            this.ask_for(Asked::List(list), cx);
                        });
                    });
                    self.guilds.soon.insert(list, waiting);
                }
                After::Gone(guild) => self.gone(Route::guild(guild, None), cx),
            }
        }
    }

    pub(super) fn is_guild_gone(&self, guild: i64) -> bool {
        self.guilds().are_known() && self.guilds().guild(guild).is_none()
    }

    fn guild_open(&self, cx: &mut Context<Self>) -> Option<(i64, Option<i64>)> {
        match Pages::of(cx).read(cx).now() {
            Some(Route::Guild { guild, channel, .. }) => Some((*guild, *channel)),
            _ => None,
        }
    }

    /// Asks for what's in the guild that's open, if it isn't known, and goes to the channel it was left at, or its first,
    /// if none is open there or that one's gone.
    pub(super) fn enter_guild(&mut self, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.guild_open(cx) else { return };
        if self.opened.is_none() {
            return;
        }
        if !self.guilds().has_members(guild) {
            self.ask_unless_asked(Asked::Members(guild), cx);
        }
        let Some(opened) = self.opened.as_ref() else { return };
        let guilds = self.guilds.guilds.clone();
        let guilds = guilds.borrow();
        let Some(layout) = guilds.layout(guild) else {
            return self.ask_unless_asked(Asked::Guild(guild), cx);
        };
        if let Some(open) = channel.and_then(|id| layout.channel(id)) {
            self.guilds.missing = None;
            let (viewers, is_known) =
                (Asked::Viewers(guild, open.id), guilds.viewers(open.id).is_some());
            // A voice channel would only show who's talking.
            if matches!(open.kind, ChannelType::Text | ChannelType::List | ChannelType::Doc) {
                opened.last.turn_channel(guild, open.id);
                Self::keep_last(opened, cx);
            }
            if !is_known {
                self.ask_unless_asked(viewers, cx);
            }
            return;
        }
        // It may be newer than what's known.
        if channel.is_some() && self.guilds.missing != channel {
            return self.ask_unless_asked(Asked::Guild(guild), cx);
        }
        if let Some(first) = layout.first(opened.last.channel(guild)) {
            let route = Route::guild(guild, Some(first.id));
            Pages::of(cx).update(cx, |pages, cx| pages.replace(route, cx));
        }
    }

    /// For what's in those that nobody has opened yet, too.
    pub fn ask_all_guilds(&mut self, cx: &mut Context<Self>) {
        let unopened = self.guilds().unopened();
        for guild in unopened {
            self.ask_unless_asked(Asked::Guild(guild), cx);
        }
    }

    /// A channel that's mentioned may be in a guild that wasn't opened: they're all asked for, once.
    pub fn seek_channels(&mut self, cx: &mut Context<Self>) {
        if self.guilds().are_known() && !std::mem::replace(&mut self.guilds.has_sought, true) {
            self.ask_all_guilds(cx);
        }
    }

    fn ask_unless_asked(&mut self, what: Asked, cx: &mut Context<Self>) {
        if !self.guilds.asking.contains_key(&what) {
            self.ask_for(what, cx);
        }
    }
}
