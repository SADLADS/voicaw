//! The guilds whoever's logged in is in (`hooks/useGuildList.js`): asked for, following the news, and which channel one opens
//! at (`GuildView.jsx`).

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Task};
use serde_json::Value;
use voicaw_client::guilds::rail::Item;
use voicaw_client::guilds::{After, Guilds, List, ask_guild, save_rail};
use voicaw_client::pages::Route;
use voicaw_client::permissions::ChannelType;
use voicaw_client::server::News;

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
}

pub(super) struct Guilded {
    guilds: Guilds,
    /// What's asked for just now, and whether it has to be again after that.
    asking: HashMap<Asked, bool>,
    /// By list: what's to be asked in a moment.
    soon: HashMap<List, Task<()>>,
    /// A channel that isn't in its guild, as the server's just said again.
    missing: Option<i64>,
}

impl Guilded {
    pub(super) fn new(me: i64) -> Self {
        let guilds = Guilds::new(me);
        Self { guilds, asking: HashMap::new(), soon: HashMap::new(), missing: None }
    }
}

impl Home {
    pub fn guilds(&self) -> &Guilds {
        &self.guilds.guilds
    }

    /// What the server said of a guild that's just been made, joined or changed.
    pub fn put_guild(&mut self, said: &Value, cx: &mut Context<Self>) {
        let after = self.guilds.guilds.put(said);
        self.do_after(after, cx);
        self.enter_guild(cx);
        self.changed(cx);
    }

    /// Something else that it answered to a change.
    pub fn change_guilds(&mut self, change: impl FnOnce(&mut Guilds), cx: &mut Context<Self>) {
        change(&mut self.guilds.guilds);
        self.changed(cx);
    }

    /// They aren't in it any more.
    pub fn left_guild(&mut self, guild: i64, cx: &mut Context<Self>) {
        self.guilds.guilds.remove(guild);
        self.gone(Route::Guild { guild, channel: None }, cx);
        self.changed(cx);
    }

    /// In another order or other folders, at once. If the server won't have it, it's as it was.
    pub fn set_rail(&mut self, items: &[Item], cx: &mut Context<Self>) {
        let (order, folders) = self.guilds.guilds.set_rail(items);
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
            };
            let _ = this.update(cx, |this, cx| {
                let is_again = this.guilds.asking.remove(&what) == Some(true);
                let mut after = Vec::new();
                let guilds = &mut this.guilds.guilds;
                match (what, answer) {
                    (Asked::List(list), Ok(answer)) => guilds.take(list, &answer),
                    (Asked::Guild(_), Ok(answer)) => after = guilds.put(&answer),
                    (Asked::List(List::Folders), Err(_)) => guilds.without_folders(),
                    // It's asked for again with the next connection.
                    (_, Err(_)) => {}
                }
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
        let after = self.guilds.guilds.hear(news);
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
                After::Gone(guild) => self.gone(Route::Guild { guild, channel: None }, cx),
            }
        }
    }

    pub(super) fn is_guild_gone(&self, guild: i64) -> bool {
        self.guilds().are_known() && self.guilds().guild(guild).is_none()
    }

    fn guild_open(&self, cx: &mut Context<Self>) -> Option<(i64, Option<i64>)> {
        match Pages::of(cx).read(cx).now() {
            Some(Route::Guild { guild, channel }) => Some((*guild, *channel)),
            _ => None,
        }
    }

    /// Asks for what's in the guild that's open, if it isn't known, and goes to the channel it was left at, or its first,
    /// if none is open there or that one's gone.
    pub(super) fn enter_guild(&mut self, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.guild_open(cx) else { return };
        let Some(opened) = self.opened.as_ref() else { return };
        let Some(layout) = self.guilds.guilds.layout(guild) else {
            return self.ask_unless_asked(guild, cx);
        };
        if let Some(open) = channel.and_then(|id| layout.channel(id)) {
            self.guilds.missing = None;
            // A voice channel would only show who's talking.
            if matches!(open.kind, ChannelType::Text | ChannelType::List | ChannelType::Doc) {
                opened.last.turn_channel(guild, open.id);
                Self::keep_last(opened, cx);
            }
            return;
        }
        // It may be newer than what's known.
        if channel.is_some() && self.guilds.missing != channel {
            return self.ask_unless_asked(guild, cx);
        }
        if let Some(first) = layout.first(opened.last.channel(guild)) {
            let route = Route::Guild { guild, channel: Some(first.id) };
            Pages::of(cx).update(cx, |pages, cx| pages.replace(route, cx));
        }
    }

    fn ask_unless_asked(&mut self, guild: i64, cx: &mut Context<Self>) {
        let what = Asked::Guild(guild);
        if !self.guilds.asking.contains_key(&what) {
            self.ask_for(what, cx);
        }
    }
}
