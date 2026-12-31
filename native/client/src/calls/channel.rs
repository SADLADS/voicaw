//! Being in a guild's voice channel (`joinVoice` and what's after it in `client/src/voice/voiceClient.js`, `rejoin.js`,
//! `server/voice.js`). There's one at a time, and never one beside a call: each takes the other's place.

use std::time::Duration;

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep};

use super::notice::Stopped;
use super::state::State;
use super::{BITS_PER_SECOND, Calls, Ended, Notice, Order, Room, Told};
use crate::muting::Muting;
use crate::server::{Failure, network};
use crate::streaming::Limit;

/// How long it's tried to come back to one that was lost.
const COMES_BACK_FOR: Duration = Duration::from_mins(5);
/// Before each time that's tried, the last again and again.
const WAITS: [Duration; 5] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];

/// The voice channel this device is in, or about to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InChannel {
    pub guild: i64,
    pub channel: i64,
    /// It was lost, and is joined again.
    pub is_lost: bool,
}

impl InChannel {
    /// What its room is called here, as a call's is by its id.
    pub fn room(&self) -> String {
        format!("channel {}", self.channel)
    }
}

pub(super) struct Channel {
    at: InChannel,
    /// Which time any was joined: what's still on its way for another counts no more.
    turn: u64,
    /// How often it was tried to come back, and since when.
    tries: usize,
    since: Instant,
    /// How well voices are sent.
    bits: watch::Sender<u64>,
}

/// What the server gives whoever's to be in one.
#[derive(Deserialize)]
struct Granted {
    url: String,
    token: String,
    #[serde(default = "usual_bits")]
    bitrate: u64,
    #[serde(rename = "streamLimit", default)]
    limit: Value,
}

fn usual_bits() -> u64 {
    BITS_PER_SECOND
}

/// Trying again is of no use: they may not, or it isn't there any more.
fn is_refused(failure: &Failure) -> bool {
    match failure.status {
        Some(503) => true,
        Some(408 | 429) | None => false,
        Some(status) => (400..500).contains(&status),
    }
}

impl State {
    /// None: they're there already. Otherwise the turn it is.
    fn go_in(&mut self, guild: i64, channel: i64) -> Option<u64> {
        if self.channel.as_ref().is_some_and(|it| it.at.channel == channel && !it.at.is_lost) {
            return None;
        }
        self.empty_room();
        self.notice = None;
        self.turns += 1;
        self.channel = Some(Channel {
            at: InChannel { guild, channel, is_lost: false },
            turn: self.turns,
            tries: 0,
            since: Instant::now(),
            bits: watch::Sender::new(BITS_PER_SECOND),
        });
        Some(self.turns)
    }

    fn go_out(&mut self, why: Option<Notice>) -> bool {
        if self.channel.take().is_none() {
            return false;
        }
        self.empty_room();
        self.notice = why;
        true
    }

    /// It's the room of the channel they're in.
    pub(super) fn is_channel(&self, room: &str) -> bool {
        let channel = self.channel.as_ref().map(|channel| channel.at.room());
        channel.is_some_and(|channel| channel == room) && self.room.as_deref() == Some(room)
    }

    fn empty_room(&mut self) {
        if self.room.take().is_some() {
            self.order(Order::Leave);
        }
    }

    /// It's joined again from the start, in another turn.
    fn come_back(&mut self) -> Option<u64> {
        self.channel.as_ref()?;
        self.empty_room();
        self.turns += 1;
        let channel = self.channel.as_mut()?;
        channel.at.is_lost = true;
        (channel.turn, channel.tries, channel.since) = (self.turns, 0, Instant::now());
        Some(self.turns)
    }

    fn in_turn(&mut self, turn: u64) -> Option<&mut Channel> {
        self.channel.as_mut().filter(|channel| channel.turn == turn)
    }

    /// How long to wait before it's tried. None: it isn't any more.
    fn next_try(&mut self, turn: u64) -> Option<Duration> {
        let channel = self.in_turn(turn)?;
        if !channel.at.is_lost {
            return Some(Duration::ZERO);
        }
        if channel.since.elapsed() > COMES_BACK_FOR {
            self.go_out(Some(Notice::of("voice.errors.lost")));
            return None;
        }
        channel.tries += 1;
        Some(WAITS[(channel.tries - 1).min(WAITS.len() - 1)])
    }

    fn let_in(&mut self, turn: u64, granted: Granted) {
        let Some(channel) = self.in_turn(turn) else { return };
        channel.bits.send_replace(granted.bitrate);
        let room = Room {
            call: channel.at.room(),
            address: granted.url,
            token: granted.token,
            key: None,
            limit: Limit::read(&granted.limit),
            bits: channel.bits.subscribe(),
        };
        self.room = Some(room.call.clone());
        self.order(Order::Enter(room));
    }

    /// Whether it's tried again.
    fn not_let_in(&mut self, turn: u64, failure: Failure) -> bool {
        let Some(channel) = self.in_turn(turn) else { return false };
        let is_lost = channel.at.is_lost;
        if is_lost && !is_refused(&failure) {
            return true;
        }
        let otherwise = if is_lost { "voice.errors.lost" } else { "voice.errors.connect" };
        self.go_out(Some(Stopped::from(failure).notice(otherwise)));
        false
    }
}

/// What's said to whoever's out without having left.
fn why_out(end: Ended) -> &'static str {
    match end {
        Ended::Elsewhere => "voice.errors.otherDevice",
        Ended::Removed => "voice.errors.removed",
        Ended::Closed => "voice.errors.closed",
        Ended::Lost => "voice.errors.lost",
    }
}

impl Calls {
    /// The voice channel this device is in, or about to be.
    pub fn channel(&self) -> Option<InChannel> {
        self.state().channel.as_ref().map(|channel| channel.at)
    }

    /// Joins one, and leaves any other, or hangs up.
    pub fn join_channel(&self, guild: i64, channel: i64) {
        if self.state().is_in {
            self.hang_up();
        }
        if let Some(turn) = self.change(|state| state.go_in(guild, channel)) {
            self.come_in_channel(turn);
        }
    }

    /// Done once the server knows, for whoever needs to wait for that.
    pub fn leave_channel(&self) -> Option<JoinHandle<()>> {
        let was_in = self.change(|state| state.go_out(None));
        // It's told even if we were lost to it.
        was_in.then(|| self.ask(Method::DELETE, "voice".to_owned()))
    }

    /// Who's in a channel with us sees whether we're heard and hear them.
    pub fn set_muting(&self, muting: Muting) {
        let is_told = {
            let mut state = self.state();
            std::mem::replace(&mut state.muting, muting) != muting && state.channel.is_some()
        };
        if is_told {
            let told = self.0.server.ask(Method::PUT, "voice/state").with(&said(muting)).done();
            // Nothing else depends on it.
            network().spawn(async move { drop(told.await) });
        }
    }

    fn come_in_channel(&self, turn: u64) {
        let this = self.clone();
        network().spawn(async move {
            while let Some(wait) = this.change(|state| state.next_try(turn)) {
                sleep(wait).await;
                let Some((at, muting)) = this.in_turn(turn) else { return };
                let path = format!("guilds/{}/channels/{}/voice", at.guild, at.channel);
                match this.0.server.post(path, &said(muting)).send().await {
                    Ok(granted) => return this.change(|state| state.let_in(turn, granted)),
                    Err(why) => {
                        if !this.change(|state| state.not_let_in(turn, why)) {
                            return;
                        }
                    }
                }
            }
        });
    }

    fn in_turn(&self, turn: u64) -> Option<(InChannel, Muting)> {
        let mut state = self.state();
        let at = state.in_turn(turn)?.at;
        Some((at, state.muting))
    }

    fn come_back(&self) {
        if let Some(turn) = self.change(State::come_back) {
            self.come_in_channel(turn);
        }
    }

    /// What came of being in its room.
    pub(super) fn tell_channel(&self, what: Told) {
        match what {
            Told::Entered => self.change(|state| {
                if let Some(channel) = &mut state.channel {
                    channel.at.is_lost = false;
                }
            }),
            Told::Out(Ended::Lost) => {
                self.state().room = None;
                self.come_back();
            }
            Told::Out(end) => self.change(|state| {
                state.room = None;
                state.go_out(Some(Notice::of(why_out(end))));
            }),
            // There's no key in a channel that somebody could send without.
            Told::NotEntered | Told::Unencrypted => {
                let turn = self.change(|state| {
                    state.room = None;
                    let channel = state.channel.as_ref()?;
                    if channel.at.is_lost {
                        return Some(channel.turn);
                    }
                    state.go_out(Some(Notice::of("voice.errors.connect")));
                    None
                });
                if let Some(turn) = turn {
                    self.come_in_channel(turn);
                }
            }
        }
    }

    pub(super) fn hear_of_channel(&self, kind: &str, body: &Value) {
        let Some(at) = self.channel() else { return };
        match kind {
            // The server's there again: so may the channel be, sooner than it would be tried.
            "presence_snapshot" => {
                let waits = at.is_lost && self.state().room.is_none();
                if waits {
                    self.come_back();
                }
            }
            // Somebody moved us to another one: every device of ours hears of it, but only this one is there.
            "guild_voice_move" => {
                let to = body["channelId"].as_i64();
                if body["guildId"] == at.guild
                    && body["fromChannelId"] == at.channel
                    && let Some(to) = to
                {
                    self.join_channel(at.guild, to);
                }
            }
            "guild_voice_channel" if body["channelId"] == at.channel => {
                if body["moved"] == true {
                    // To another server.
                    if !at.is_lost && self.state().room.is_some() {
                        self.come_back();
                    }
                } else if let (Some(bits), Some(channel)) =
                    (body["bitrate"].as_u64(), &self.state().channel)
                {
                    channel.bits.send_replace(bits);
                }
            }
            _ => {}
        }
    }
}

fn said(muting: Muting) -> Value {
    json!({ "selfMute": muting.is_muted(), "selfDeaf": muting.is_deafened() })
}

#[cfg(test)]
mod tests {
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;

    fn new() -> (State, UnboundedReceiver<Order>) {
        let (orders, given) = unbounded_channel();
        (State::new(1, orders), given)
    }

    fn granted() -> Granted {
        let answer = json!({ "url": "ws://there", "token": "t", "bitrate": 96_000 });
        Granted::deserialize(answer).unwrap()
    }

    fn failed(status: Option<u16>) -> Failure {
        Failure { status, ..Failure::odd() }
    }

    fn entered(given: &mut UnboundedReceiver<Order>) -> Room {
        let Ok(Order::Enter(room)) = given.try_recv() else { panic!("no room") };
        room
    }

    #[test]
    fn one_channel_takes_the_place_of_another() {
        let (mut state, mut given) = new();
        let first = state.go_in(5, 50).unwrap();
        assert_eq!(state.go_in(5, 50), None);
        let second = state.go_in(5, 51).unwrap();
        // What was still on its way for the first.
        state.let_in(first, granted());
        assert!(given.try_recv().is_err());
        state.let_in(second, granted());
        let room = entered(&mut given);
        assert_eq!((room.call.as_str(), *room.bits.borrow()), ("channel 51", 96_000));
        assert!(room.key.is_none());
        assert!(state.go_out(None) && !state.go_out(None));
        assert!(matches!(given.try_recv(), Ok(Order::Leave)));
    }

    #[test]
    fn one_that_was_lost_is_joined_again() {
        let (mut state, _given) = new();
        let turn = state.go_in(5, 50).unwrap();
        assert_eq!(state.next_try(turn), Some(Duration::ZERO));
        let turn = state.come_back().unwrap();
        let waits: Vec<_> = (0..6).map(|_| state.next_try(turn).unwrap().as_secs()).collect();
        assert_eq!(waits, [0, 1, 2, 5, 10, 10]);
        // Without an answer it's tried again, but not once they may not any more.
        assert!(state.not_let_in(turn, failed(None)));
        assert!(state.not_let_in(turn, failed(Some(502))));
        assert!(state.not_let_in(turn, failed(Some(429))));
        assert!(!state.not_let_in(turn, failed(Some(403))));
        assert!(state.channel.is_none() && state.notice.is_some());
        assert_eq!(state.next_try(turn), None);
        assert_eq!(state.come_back(), None);
    }

    #[test]
    fn some_answers_are_a_no() {
        for status in [400, 403, 404, 503] {
            assert!(is_refused(&failed(Some(status))), "{status}");
        }
        for status in [None, Some(408), Some(429), Some(500), Some(502)] {
            assert!(!is_refused(&failed(status)), "{status:?}");
        }
    }

    #[test]
    fn the_first_time_is_only_tried_once() {
        let (mut state, _given) = new();
        let turn = state.go_in(5, 50).unwrap();
        assert!(!state.not_let_in(turn, failed(None)));
        assert!(state.channel.is_none() && state.notice.is_some());
    }

    #[test]
    fn a_call_takes_its_place() {
        let (mut state, mut given) = new();
        let turn = state.go_in(5, 50).unwrap();
        state.let_in(turn, granted());
        let room = entered(&mut given);
        state.enter(Room { call: "one".into(), ..room });
        assert!(state.channel.is_none());
        assert_eq!(state.room.as_deref(), Some("one"));
    }
}
