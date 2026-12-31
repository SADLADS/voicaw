//! Calls with somebody, and in groups: ringing, being rung, answering, declining, hanging up
//! (`client/src/voice/callClient.js`, `server/calls.js`). Each has a key of its own that the server can't read. And being in
//! a guild's voice channel, which has none.
//!
//! What carries the sound is somebody else's (`voicaw-call`, which this is built and checked without): it does what the
//! [`Order`]s say, and tells what comes of it with [`Calls::tell`].

mod answered;
mod channel;
mod notice;
mod state;
#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use self::answered::Answered;
pub use self::channel::InChannel;
pub use self::notice::Notice;
use self::notice::Stopped;
use self::state::{Offer, State};
use crate::account::Session;
use crate::chat::{CallKey, Chats, Person, Sealed, Trouble};
use crate::device::Device;
use crate::encryption;
use crate::server::{Failure, News, Server, heavy, network};
use crate::streaming::Limit;

/// As a voice is sent in a call, and in a channel where nobody chose anything else.
pub const BITS_PER_SECOND: u64 = 64_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Somebody {
    pub id: i64,
    /// As the server calls them: whoever shows it may know a better one.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum With {
    Person(Somebody),
    Group {
        id: String,
        /// Who's in the call.
        inside: Vec<i64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Ringing,
    /// It's been answered, but nobody's heard yet.
    Connecting,
    Active,
}

/// The call this device has started, is rung for, or is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub id: String,
    pub with: With,
    pub caller: Somebody,
    /// We've started it.
    pub is_ours: bool,
    pub stage: Stage,
    /// By this device's clock, in milliseconds.
    pub answered_at: Option<i64>,
}

impl Call {
    /// It rings here, and can be answered.
    pub fn is_offered(&self) -> bool {
        self.stage == Stage::Ringing && !self.is_ours
    }
}

/// Where the sound and pictures of a call or a voice channel are.
pub struct Room {
    /// Its id, or [`InChannel::room`].
    pub call: String,
    pub address: String,
    pub token: String,
    /// None: it's a voice channel, which isn't private to the server.
    pub key: Option<CallKey>,
    /// Of our screen.
    pub limit: Limit,
    /// How well our voice is sent, in bits a second. It may change in a voice channel.
    pub bits: watch::Receiver<u64>,
}

/// One that comes later takes the place of those before it.
pub enum Order {
    Enter(Room),
    Leave,
}

/// Why somebody's out of a room without having left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// They joined it with something else.
    Elsewhere,
    Removed,
    Closed,
    /// The connection is.
    Lost,
}

/// What came of being in a call's room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Entered,
    /// It couldn't be entered. Not if another order took its place.
    NotEntered,
    /// Without being told to leave: the others hung up, or the connection's gone for good.
    Out(Ended),
    /// Somebody sends without the call's key. It isn't to be played.
    Unencrypted,
}

/// What the server gives whoever's to be in a call.
#[derive(Deserialize)]
struct Granted {
    call: Offer,
    url: String,
    token: String,
    #[serde(rename = "streamLimit", default)]
    limit: Value,
}

impl Granted {
    fn room(self, key: CallKey) -> Room {
        let limit = Limit::read(&self.limit);
        // It stays as it is.
        let bits = watch::channel(BITS_PER_SECOND).1;
        let (address, token) = (self.url, self.token);
        Room { call: self.call.id, address, token, key: Some(key), limit, bits }
    }
}

struct Inner {
    server: Server,
    chats: Chats,
    answered: Answered,
    state: Mutex<State>,
    changed: watch::Sender<()>,
}

/// Of whoever's logged in. Copies are the same.
#[derive(Clone)]
pub struct Calls(Arc<Inner>);

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

impl Calls {
    /// Waits for the disk.
    pub fn new(
        chats: &Chats,
        device: &Arc<Device>,
        session: &Session,
    ) -> Result<(Self, UnboundedReceiver<Order>), Trouble> {
        let server = chats.server().clone();
        let answered = Answered::open(device, server.place(), session)?;
        let (orders, given) = unbounded_channel();
        let state = Mutex::new(State::new(session.account.id, orders));
        let changed = watch::channel(()).0;
        let this = Self(Arc::new(Inner { server, chats: chats.clone(), answered, state, changed }));
        // It has the chats, so they don't have it.
        let told = Arc::downgrade(&this.0);
        chats.tell_calls(move |group, call| {
            if let Some(this) = told.upgrade() {
                Self(this).change(|state| state.note(group, Offer::deserialize(call).ok()));
            }
        });
        Ok((this, given))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let answer = change(&mut self.state());
        self.0.changed.send_replace(());
        answer
    }

    /// Tells whenever something's different.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.0.changed.subscribe()
    }

    pub fn now(&self) -> Option<Call> {
        self.state().call.clone()
    }

    /// The call that goes on in a group, as somebody who isn't in it sees it.
    pub fn in_group(&self, group: &str) -> Option<Call> {
        let state = self.state();
        state.going.get(group).map(|offer| offer.call(state.me, Stage::Active, now()))
    }

    /// Why there's no call any more.
    pub fn read_notice<T>(&self, read: impl FnOnce(&Notice) -> T) -> Option<T> {
        self.state().notice.as_ref().map(read)
    }

    pub fn dismiss_notice(&self) {
        self.change(|state| state.notice = None);
    }

    /// What the server tells of.
    pub fn hear(&self, news: &News) {
        let News::Event { kind, body } = news else { return };
        self.hear_of_channel(kind, body);
        let offer = || Offer::deserialize(&body["call"]).ok();
        match kind.as_str() {
            // It's connected again: a call may have begun, been answered or ended meanwhile.
            "presence_snapshot" => self.catch_up(),
            "call_incoming" => offer().into_iter().for_each(|offer| self.rings(offer)),
            "call_update" => {
                let Some(offer) = offer() else { return };
                self.change(|state| state.changed(&offer, now()));
            }
            "call_end" => {
                let Some(id) = body["id"].as_str() else { return };
                let why = body["reason"].as_str().unwrap_or_default();
                self.change(|state| state.over(id, why));
            }
            "group_dm_update" => {
                let left = self.state().is_left(body);
                if let Some(call) = left {
                    self.end(&call, "calls.errors.memberLeft");
                }
            }
            _ => {}
        }
    }

    fn rings(&self, offer: Offer) {
        let is_answered = self.0.answered.has(&offer.id);
        self.change(|state| state.rings(offer, is_answered, now()));
    }

    pub fn tell(&self, call: &str, what: Told) {
        let is_channel = self.state().is_channel(call);
        if is_channel {
            return self.tell_channel(what);
        }
        match what {
            Told::Entered => {}
            Told::Unencrypted => self.end(call, "calls.errors.unencrypted"),
            Told::Out(_) => {
                let was_there = self.change(|state| {
                    let was_there = state.room.take_if(|room| room == call).is_some();
                    was_there && state.is_at(call)
                });
                // Is it over? Its end may not have reached us.
                if was_there {
                    self.catch_up();
                }
            }
            Told::NotEntered => {
                let was_there = self.change(|state| {
                    if state.room.take_if(|room| room == call).is_none() {
                        return false;
                    }
                    state.notice = Some(Notice::of("voice.errors.connect"));
                    state.is_at(call) && state.clear().is_some()
                });
                // The others aren't left waiting.
                if was_there {
                    self.ask(Method::DELETE, format!("dm-calls/{call}"));
                }
            }
        }
    }

    /// Something about it can't be trusted.
    fn end(&self, call: &str, why: &'static str) {
        if self.state().is_at(call) {
            self.hang_up();
            self.change(|state| state.notice = Some(Notice::of(why)));
        }
    }

    /// Asks the server for something that's done here already, whatever it answers.
    fn ask(&self, method: Method, path: String) -> JoinHandle<()> {
        let asked = self.0.server.ask(method, path).done();
        network().spawn(async move { drop(asked.await) })
    }

    /// Everybody in the call is told whose screen we watch. It says who that is by their id.
    pub fn watches(&self, whom: Option<&str>) {
        let body = json!({ "watching": whom.and_then(|id| id.parse::<i64>().ok()) });
        let told = self.0.server.ask(Method::PUT, "voice/watching").with(&body).done();
        // Nothing else depends on it.
        network().spawn(async move { drop(told.await) });
    }

    fn catch_up(&self) {
        let this = self.clone();
        // Without an answer it's asked for again once there's a connection.
        network().spawn(async move { drop(this.compare().await) });
    }

    /// Compares what's here with what the server has.
    async fn compare(&self) -> Result<(), Failure> {
        let before = self.now().map(|call| call.id);
        let there = self.0.server.get("dm-calls/current").send::<Option<Offer>>().await?;
        let rings = self.change(|state| {
            // One that began after it was asked may not be in the answer.
            if state.call.is_some() && state.call.as_ref().map(|call| &call.id) == before.as_ref() {
                state.compare(there.as_ref(), now());
            }
            let is_new =
                |there: &Offer| there.rings_for(state.me) && !state.finished.contains(&there.id);
            there.filter(|there| state.call.is_none() && is_new(there))
        });
        if let Some(offer) = rings {
            self.rings(offer);
        }
        Ok(())
    }

    /// Calls somebody, unless there's a call already.
    pub fn start(&self, person: Person) {
        let id = encryption::uuid();
        let (me, them) = (self.me(), Somebody { id: person.id, name: person.username.clone() });
        let call = Call {
            id: id.clone(),
            with: With::Person(them),
            caller: me,
            is_ours: true,
            stage: Stage::Ringing,
            answered_at: None,
        };
        if !self.begin(call) {
            return;
        }
        let this = self.clone();
        network().spawn(async move {
            let rung = this.ring(&id, person).await;
            if !this.come_in(&id, rung, None, "calls.errors.start") {
                this.ask(Method::DELETE, format!("dm-calls/{id}"));
            }
        });
    }

    async fn ring(&self, id: &str, person: Person) -> Result<(CallKey, Granted), Stopped> {
        let callee = person.id;
        let (key, envelope) = self.0.chats.new_call_key(person, id).await?;
        let body = json!({ "calleeId": callee, "callId": id, "keyEnvelope": envelope });
        Ok((key, self.0.server.post("dm-calls", &body).send().await?))
    }

    /// Starts a call in a group, or joins the one there is.
    pub fn start_in_group(&self, group: &str) {
        let there = self.state().going.get(group).cloned();
        if let Some(offer) = there {
            self.join(offer);
            return;
        }
        let id = encryption::uuid();
        let me = self.me();
        let call = Call {
            id: id.clone(),
            with: With::Group { id: group.to_owned(), inside: vec![me.id] },
            caller: me,
            is_ours: true,
            stage: Stage::Connecting,
            answered_at: None,
        };
        if !self.begin(call) {
            return;
        }
        let (this, group) = (self.clone(), group.to_owned());
        network().spawn(async move {
            let rung = this.ring_group(&id, &group).await;
            // Somebody's been faster: then it's theirs.
            if let Err(Stopped::Trouble(Trouble::Server(failure))) = &rung
                && failure.status == Some(409)
                && let Ok(theirs) = Offer::deserialize(&failure.answer["call"])
            {
                if this.change(|state| state.is_at(&id) && state.clear().is_some()) {
                    this.join(theirs);
                }
                return;
            }
            if !this.come_in(&id, rung, Some(Stage::Active), "calls.errors.start") {
                this.ask(Method::DELETE, format!("dm-calls/{id}"));
            }
        });
    }

    async fn ring_group(&self, id: &str, group: &str) -> Result<(CallKey, Granted), Stopped> {
        let (key, epoch, envelope) = self.0.chats.new_group_call_key(group, id).await?;
        let body = json!({ "callId": id, "epoch": epoch, "keyEnvelope": envelope });
        let path = format!("group-dms/{group}/call");
        Ok((key, self.0.server.post(path, &body).send().await?))
    }

    /// Answers the call that rings here.
    pub fn answer(&self) {
        let offer = self.change(|state| {
            let call = state.call.as_ref().filter(|call| call.is_offered())?.clone();
            let offer = state.offer.take()?;
            state.begin(Call { stage: Stage::Connecting, ..call });
            Some(offer)
        });
        if let Some(offer) = offer {
            self.accept(offer);
        }
    }

    fn join(&self, offer: Offer) {
        let (me, _) = self.0.chats.me();
        if self.begin(offer.call(me, Stage::Connecting, now())) {
            self.accept(offer);
        }
    }

    /// Of the call this device has just begun to be in.
    fn accept(&self, offer: Offer) {
        let this = self.clone();
        network().spawn(async move {
            let accepted = match &offer.group_id {
                Some(group) => this.accept_in_group(&offer, group).await,
                None => this.accept_from(&offer).await,
            };
            let is_group = offer.group_id.is_some();
            let otherwise = if is_group { "calls.errors.join" } else { "calls.errors.answer" };
            if !this.come_in(&offer.id, accepted, Some(Stage::Active), otherwise) && !is_group {
                // It isn't hung up: another device may have answered, and that one's call is to go on.
                this.ask(Method::POST, format!("dm-calls/{}/decline", offer.id));
            }
        });
    }

    async fn accept_from(&self, offer: &Offer) -> Result<(CallKey, Granted), Stopped> {
        let Offer { id, caller_id, key_envelope, .. } = offer;
        if self.0.answered.has(id) {
            return Err(Trouble::Refused.into());
        }
        let people = self.0.chats.people().await?;
        let caller = people.into_iter().find(|person| person.id == *caller_id);
        let caller = caller.ok_or_else(|| Stopped::Said(Notice::of("calls.errors.unknownUser")))?;
        let key = self.0.chats.call_key(caller, id, key_envelope).await?;
        let granted = self.granted(id).await?;
        let (this, id) = (self.clone(), id.clone());
        // Without room on the disk it's known until the app's closed.
        let _ = heavy(move || this.0.answered.add(&id)).await;
        Ok((key, granted))
    }

    async fn accept_in_group(
        &self,
        offer: &Offer,
        group: &str,
    ) -> Result<(CallKey, Granted), Stopped> {
        let sealed = Sealed {
            call: offer.id.clone(),
            by: offer.caller_id,
            epoch: offer.key_epoch.unwrap_or_default(),
            envelope: offer.key_envelope.clone(),
        };
        let key = self.0.chats.group_call_key(group, sealed).await??;
        Ok((key, self.granted(&offer.id).await?))
    }

    async fn granted(&self, id: &str) -> Result<Granted, Failure> {
        self.0.server.ask(Method::POST, format!("dm-calls/{id}/accept")).send().await
    }

    /// The server's let us in, or not: then the call's gone from here, with why, and this is false, unless it had gone
    /// already. `stage`: how far it is now, if that's another. `otherwise`: what's said if there's no reason.
    fn come_in(
        &self,
        id: &str,
        granted: Result<(CallKey, Granted), Stopped>,
        stage: Option<Stage>,
        otherwise: &'static str,
    ) -> bool {
        let was_let_in = granted.is_ok();
        let is_unheard = self.change(|state| {
            if !state.is_at(id) {
                // It's been hung up meanwhile, which the server may have heard of too soon. It takes that for whichever
                // call we're in, so not if there's another.
                return Some(state.call.is_none() && was_let_in);
            }
            let (key, granted) = match granted {
                Ok(granted) => granted,
                Err(stopped) => {
                    state.clear();
                    state.notice = Some(stopped.notice(otherwise));
                    return None;
                }
            };
            if let Some(stage) = stage {
                state.set_going(&granted.call);
                state.call = Some(granted.call.call(state.me, stage, now()));
            }
            state.enter(granted.room(key));
            Some(false)
        });
        if is_unheard == Some(true) {
            self.ask(Method::DELETE, format!("dm-calls/{id}"));
        }
        is_unheard.is_some()
    }

    fn me(&self) -> Somebody {
        let (id, name) = self.0.chats.me();
        Somebody { id, name: name.to_owned() }
    }

    fn begin(&self, call: Call) -> bool {
        self.change(|state| {
            let is_free = state.call.is_none();
            if is_free {
                state.begin(call);
            }
            is_free
        })
    }

    /// Doesn't answer the call that rings here.
    pub fn decline(&self) {
        let declined = self.change(|state| {
            state.call.as_ref().filter(|call| call.is_offered())?;
            state.clear()
        });
        if let Some(call) = declined {
            self.ask(Method::POST, format!("dm-calls/{}/decline", call.id));
        }
    }

    /// Whether that's what this device is in, or on its way to.
    pub fn is_in_room(&self, room: &str) -> bool {
        self.state().room.as_deref() == Some(room)
    }

    /// In a call or a voice channel, or about to be in its room.
    pub fn is_somewhere(&self) -> bool {
        let state = self.state();
        state.room.is_some() || state.channel.is_some()
    }

    /// Out of everything. Each is done once the server knows.
    pub fn leave(&self) -> Vec<JoinHandle<()>> {
        self.hang_up().into_iter().chain(self.leave_channel()).collect()
    }

    /// Hangs up, or leaves a group's call. Done once the server knows, for whoever needs to wait for that.
    pub fn hang_up(&self) -> Option<JoinHandle<()>> {
        let call = self.change(|state| {
            let call = state.clear()?;
            state.leave(&call.id);
            Some(call)
        })?;
        Some(self.ask(Method::DELETE, format!("dm-calls/{}", call.id)))
    }
}
