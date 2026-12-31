//! Watch Together while somebody's logged in (`voice/watchParty.js`): what's on in the voice channels they look at or are
//! in, by the server's clock, and the player of the one they're in, which goes on whatever page is open.

mod away;
mod panel;
mod player;
mod queue;
mod screening;
mod search;
mod side;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{App, AppContext, Context, Entity, EntityId, Task, Window};
use serde_json::Value;
use voicaw_client::server::{Failure, News, Server};
use voicaw_client::watch_party::{Clock, Log, Party, Place, ask};

pub use away::Away;
pub use panel::{banner, shows};
pub use player::Player;
pub use side::{Closed, Side};

use crate::calling::Calling;
use crate::full::Leave;
use crate::home::Home;
use crate::session::Sessions;

/// In ms since 1970.
fn ours() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64() * 1000.
}

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// On its channel's page.
    Page,
    /// Or it would be there, but something else is.
    Corner,
    /// Its own.
    Window,
}

/// To be observed.
pub struct WatchParty {
    home: Entity<Home>,
    calling: Entity<Calling>,
    /// By their channel, once they're known. None: there's none.
    parties: HashMap<i64, Option<Party>>,
    /// What was done in them.
    logs: HashMap<i64, Log>,
    clock: Clock,
    /// The channel whose page is open.
    page: Option<Place>,
    /// Where YouTube was let see us, although it isn't by itself.
    allowed: HashSet<i64>,
    player: Option<Entity<Player>>,
    /// The pages that have room for it.
    places: HashSet<EntityId>,
    is_in_window: bool,
    /// Where it was closed: there's none until that channel's page has room for it.
    dismissed: Option<i64>,
}

impl WatchParty {
    pub fn new(
        home: &Entity<Home>,
        calling: Entity<Calling>,
        cx: &mut Context<Home>,
    ) -> Entity<Self> {
        let home = home.clone();
        cx.new(|cx| {
            cx.subscribe(&home, Self::hear).detach();
            cx.observe(&calling, |this: &mut Self, _, cx| {
                this.settle(cx);
                if let Some(place) = this.joined(cx)
                    && !this.parties.contains_key(&place.1)
                {
                    this.ask(place, cx);
                }
            })
            .detach();
            Self {
                home,
                calling,
                parties: HashMap::new(),
                logs: HashMap::new(),
                clock: Clock::default(),
                page: None,
                allowed: HashSet::new(),
                player: None,
                places: HashSet::new(),
                is_in_window: false,
                dismissed: None,
            }
        })
    }

    /// The voice channel we're in, and its guild.
    fn joined(&self, cx: &Context<Self>) -> Option<Place> {
        self.calling.read(cx).channel().map(|at| (at.guild, at.channel))
    }

    /// What's on in a channel.
    pub fn party(&self, channel: i64) -> Option<&Party> {
        self.parties.get(&channel)?.as_ref()
    }

    pub fn log(&self, channel: i64) -> Option<&Log> {
        self.logs.get(&channel)
    }

    /// Where a party's video is now, in seconds.
    pub fn position(&self, party: &Party) -> f64 {
        party.position(self.clock.at(ours()))
    }

    pub fn player(&self) -> Option<&Entity<Player>> {
        self.player.as_ref()
    }

    pub fn spot(&self) -> Spot {
        match (self.is_in_window, self.places.is_empty()) {
            (true, _) => Spot::Window,
            (false, false) => Spot::Page,
            (false, true) => Spot::Corner,
        }
    }

    pub fn is_place(&self, page: EntityId) -> bool {
        self.places.contains(&page)
    }

    /// `page` has room for the player, or not any more.
    pub fn has_place(&mut self, page: EntityId, is_there: bool, cx: &mut Context<Self>) {
        let is_new = if is_there { self.places.insert(page) } else { self.places.remove(&page) };
        if is_new {
            self.dismissed.take_if(|_| is_there);
            cx.notify();
        }
    }

    /// Into a window of its own, or back to where it would be.
    pub fn set_in_window(&mut self, is_in_window: bool, cx: &mut Context<Self>) {
        let is_in_window = is_in_window && self.player.is_some();
        if std::mem::replace(&mut self.is_in_window, is_in_window) != is_in_window {
            cx.notify();
        }
    }

    /// Not to be watched here any more, for now.
    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.dismissed = self.joined(cx).map(|at| at.1);
        self.settle(cx);
    }

    /// Where we are, if something's on there that's to be seen.
    fn watched(&self, cx: &Context<Self>) -> Option<Place> {
        let is_on = |at: &Place| self.party(at.1).is_some() && self.dismissed != Some(at.1);
        self.joined(cx).filter(is_on)
    }

    /// The page of a channel is open.
    pub fn open(&mut self, place: Place, cx: &mut Context<Self>) {
        self.page = Some(place);
        self.ask(place, cx);
    }

    /// The channel we're in has a player as long as something's on there, unless it was closed.
    pub fn play(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let wanted = this.update(cx, |this, cx| {
            this.settle(cx);
            let place = this.watched(cx)?;
            this.player.is_none().then(|| (place, this.home.clone()))
        });
        if let Some((place, home)) = wanted {
            let player = cx.new(|cx| Player::new(this.clone(), home, place, window, cx));
            this.update(cx, |this, cx| {
                this.player = Some(player);
                cx.notify();
            });
        }
    }

    /// Takes away the player of what's over, or of a channel we've left.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let at = self.watched(cx);
        if let Some(player) = self.player.take_if(|player| Some(player.read(cx).place()) != at) {
            // It may have all of the screen.
            player.update(cx, |_, cx| cx.emit(Leave));
            self.is_in_window = false;
            cx.notify();
        }
    }

    fn ask(&self, place: Place, cx: &mut Context<Self>) {
        self.change(place, cx, async move |server| ask(&server, place).await).detach();
    }

    /// Does something about what's on there, or only asks: the answer says what's on then.
    fn change(
        &self,
        place: Place,
        cx: &mut Context<Self>,
        does: impl AsyncFnOnce(Server) -> Result<Value, Failure> + 'static,
    ) -> Task<Result<(), Failure>> {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else {
            return Task::ready(Ok(()));
        };
        cx.spawn(async move |this, cx| {
            let sent = ours();
            let said = does(server).await?;
            // Fails once everything's been closed.
            let _ = this.update(cx, |this, cx| {
                this.clock.hear_answer(&said["server_time"], sent, ours());
                if said["log"].is_array() {
                    this.logs.insert(place.1, Log::read(&said["log"]));
                }
                this.take(place.1, &said["party"], cx);
            });
            Ok(())
        })
    }

    fn take(&mut self, channel: i64, party: &Value, cx: &mut Context<Self>) {
        self.parties.insert(channel, Party::read(party));
        self.settle(cx);
        cx.notify();
    }

    fn hear(&mut self, _: Entity<Home>, news: &Rc<News>, cx: &mut Context<Self>) {
        let News::Event { kind, body } = &**news else { return };
        match kind.as_str() {
            "guild_watch_party" => {
                self.clock.hear(&body["serverTime"], ours());
                if let Some(channel) = body["channelId"].as_i64() {
                    if body["entry"].is_object() {
                        self.logs.entry(channel).or_default().add(&body["entry"]);
                    } else if body["party"].is_null() {
                        // Everybody left, and the server forgets what was done.
                        self.logs.remove(&channel);
                    }
                    self.take(channel, &body["party"], cx);
                }
            }
            // A new connection: something may have been missed.
            "presence_snapshot" => {
                let joined = self.joined(cx);
                let page = self.page.filter(|page| Some(*page) != joined);
                joined.into_iter().chain(page).for_each(|place| self.ask(place, cx));
            }
            _ => {}
        }
    }
}
