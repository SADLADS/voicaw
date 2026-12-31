//! Which call this device is in or rung for, by what the server tells and what somebody does. Nothing here waits for
//! anything: whoever changes it does what's asked for after.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::channel::Channel;
use super::notice::Notice;
use super::{Call, Order, Room, Somebody, Stage, With};
use crate::muting::Muting;

/// A call as the server tells of it.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct Offer {
    pub id: String,
    pub group_id: Option<String>,
    pub caller_id: i64,
    pub caller_username: String,
    pub callee_id: Option<i64>,
    pub key_envelope: String,
    pub key_epoch: Option<i64>,
    state: Going,
    answered_at: Option<i64>,
    /// Its clock when it said so: this device's may be minutes off.
    server_now: Option<i64>,
    ringing: Vec<i64>,
    participants: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Going {
    Ringing,
    Active,
}

impl Offer {
    pub fn rings_for(&self, me: i64) -> bool {
        match self.group_id {
            Some(_) => self.ringing.contains(&me),
            None => self.state == Going::Ringing && self.callee_id == Some(me),
        }
    }

    /// By this device's clock, in milliseconds.
    pub fn answered_at(&self, now: i64) -> Option<i64> {
        let answered = self.answered_at?;
        Some(self.server_now.map_or(answered, |there| answered - there + now))
    }

    pub fn call(&self, me: i64, stage: Stage, now: i64) -> Call {
        let caller = Somebody { id: self.caller_id, name: self.caller_username.clone() };
        let with = match &self.group_id {
            Some(id) => With::Group { id: id.clone(), inside: self.participants.clone() },
            None => With::Person(caller.clone()),
        };
        Call {
            id: self.id.clone(),
            with,
            is_ours: caller.id == me,
            caller,
            stage,
            answered_at: self.answered_at(now),
        }
    }
}

pub(super) struct State {
    pub me: i64,
    pub call: Option<Call>,
    /// The groups that have a call, whether this device is in it or not.
    pub going: HashMap<String, Offer>,
    pub notice: Option<Notice>,
    /// This device started the call, answered it or joined it.
    pub is_in: bool,
    /// The one that rings here.
    pub offer: Option<Offer>,
    /// What this device is done with: an answer the server gave before that doesn't bring it back.
    pub finished: HashSet<String>,
    /// What the server said is over: the same, for a group's.
    ended: HashSet<String>,
    /// The call or channel whose sound this device has, or is about to.
    pub room: Option<String>,
    pub channel: Option<Channel>,
    /// How often a channel was joined.
    pub turns: u64,
    pub muting: Muting,
    orders: UnboundedSender<Order>,
}

impl State {
    pub fn new(me: i64, orders: UnboundedSender<Order>) -> Self {
        Self {
            me,
            call: None,
            going: HashMap::new(),
            notice: None,
            is_in: false,
            offer: None,
            finished: HashSet::new(),
            ended: HashSet::new(),
            room: None,
            channel: None,
            turns: 0,
            muting: Muting::default(),
            orders,
        }
    }

    pub fn is_at(&self, call: &str) -> bool {
        self.call.as_ref().is_some_and(|now| now.id == call)
    }

    /// This device does something with a call: it's in it from now on.
    pub fn begin(&mut self, call: Call) {
        self.offer = None;
        self.is_in = true;
        self.call = Some(call);
    }

    pub fn clear(&mut self) -> Option<Call> {
        let call = self.call.take()?;
        self.finished.insert(call.id.clone());
        self.is_in = false;
        self.offer = None;
        Some(call)
    }

    pub fn enter(&mut self, room: Room) {
        self.room = Some(room.call.clone());
        self.channel = None;
        self.notice = None;
        self.order(Order::Enter(room));
    }

    pub fn order(&self, order: Order) {
        // Whoever has the other end is gone when the app is.
        let _ = self.orders.send(order);
    }

    pub fn leave(&mut self, call: &str) {
        if self.room.as_deref() == Some(call) {
            self.room = None;
            self.notice = None;
            self.order(Order::Leave);
        }
    }

    pub fn set_going(&mut self, offer: &Offer) {
        if let Some(group) = &offer.group_id
            && !self.ended.contains(&offer.id)
        {
            self.going.insert(group.clone(), offer.clone());
        }
    }

    /// What the server says of a group's call with the group itself: it may have begun before anything was heard here.
    pub fn note(&mut self, group: &str, there: Option<Offer>) {
        match there {
            // The one that's known was told of since.
            Some(there) if self.going.get(group).is_some_and(|known| known.id == there.id) => {}
            Some(there) if there.group_id.as_deref() == Some(group) => self.set_going(&there),
            _ => drop(self.going.remove(group)),
        }
    }

    /// `is_answered`: this device answered it before.
    pub fn rings(&mut self, offer: Offer, is_answered: bool, now: i64) {
        self.set_going(&offer);
        if self.call.is_some() || (offer.group_id.is_none() && is_answered) {
            return;
        }
        self.call = Some(offer.call(self.me, Stage::Ringing, now));
        self.offer = Some(offer);
    }

    pub fn changed(&mut self, offer: &Offer, now: i64) {
        self.set_going(offer);
        let Some(call) = self.call.as_mut().filter(|call| call.id == offer.id) else { return };
        match &mut call.with {
            With::Group { inside, .. } if self.is_in => inside.clone_from(&offer.participants),
            // It's been declined or joined on another device, or has rung long enough.
            With::Group { .. } => {
                if !offer.rings_for(self.me) {
                    self.clear();
                }
            }
            With::Person(_) if offer.state != Going::Active => {}
            With::Person(_) if self.is_in => {
                call.stage = Stage::Active;
                call.answered_at = offer.answered_at(now);
            }
            // It's been answered on another device.
            With::Person(_) => drop(self.clear()),
        }
    }

    /// `why`: `ended`, `declined`, `cancelled` or `missed`.
    pub fn over(&mut self, id: &str, why: &str) {
        self.ended.insert(id.to_owned());
        self.going.retain(|_, call| call.id != id);
        if !self.is_at(id) {
            return;
        }
        let was_in = self.is_in;
        let Some(call) = self.clear() else { return };
        self.leave(id);
        let told = match (&call.with, why) {
            (With::Group { .. }, _) if !was_in => {
                Some(("calls.notices.missedGroup", &call.caller.name))
            }
            (With::Person(them), "declined") if call.is_ours => {
                Some(("calls.notices.declined", &them.name))
            }
            (With::Person(them), "missed") if call.is_ours => {
                Some(("calls.notices.noAnswer", &them.name))
            }
            (With::Person(them), "cancelled" | "missed") if !was_in => {
                Some(("calls.notices.missed", &them.name))
            }
            _ => None,
        };
        if let Some((text, name)) = told {
            self.notice = Some(Notice::about(text, name));
        }
    }

    /// The call there is here, against the one the server says there is: something may have been missed.
    pub fn compare(&mut self, there: Option<&Offer>, now: i64) {
        let Some(Call { id, stage, .. }) = &self.call else { return };
        let same = there.filter(|there| there.id == *id);
        if !self.is_in {
            if !same.is_some_and(|there| there.rings_for(self.me)) {
                self.clear();
            }
        } else if *stage == Stage::Connecting {
            // It's on its way to the server.
        } else if let Some(there) = same {
            self.changed(there, now);
        } else {
            // It's over, unless we're still in its room, as a server that's started again forgets the calls there are and
            // people go on talking; or it's one that's only being made: that one rings and has no room yet.
            let is_in_room = self.room.as_ref() == Some(id);
            if is_in_room == (*stage == Stage::Ringing) {
                let id = id.clone();
                self.over(&id, "ended");
            }
        }
    }

    /// The call that isn't private any more, if what happened to a group makes it so: whoever left still has its key.
    /// The server tells of it, but the worst it can do with a lie is to end a call.
    pub fn is_left(&self, event: &Value) -> Option<String> {
        #[derive(Deserialize)]
        struct Entry<'a> {
            #[serde(rename = "type")]
            kind: &'a str,
        }
        let call = self.call.as_ref().filter(|_| self.is_in)?;
        let With::Group { id, .. } = &call.with else { return None };
        let entry = event["entry"]["record"].as_str()?;
        let entry: Entry = serde_json::from_str(entry).ok()?;
        let is_it = event["group"]["id"] == id.as_str() && matches!(entry.kind, "remove" | "leave");
        is_it.then(|| call.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
    use zeroize::Zeroizing;

    use super::*;
    use crate::i18n::Language;
    use crate::streaming::Limit;

    const ANN: i64 = 1;
    const BEN: i64 = 2;
    const NOW: i64 = 1_000_000;

    fn offer(id: &str, change: Value) -> Offer {
        let mut offer = json!({
            "id": id, "group_id": null, "caller_id": ANN, "caller_username": "ann", "callee_id": BEN,
            "key_envelope": "v1.x", "key_epoch": null, "state": "ringing", "answered_at": null, "server_now": 5000,
            "ringing": [BEN], "participants": [],
        });
        for (name, value) in change.as_object().unwrap() {
            offer[name] = value.clone();
        }
        serde_json::from_value(offer).unwrap()
    }

    fn active(id: &str) -> Offer {
        offer(id, json!({ "state": "active", "answered_at": 3000, "ringing": [] }))
    }

    fn in_group(id: &str, inside: Value, ringing: Value) -> Offer {
        let state = "active";
        offer(
            id,
            json!({ "group_id": "g", "state": state, "participants": inside, "ringing": ringing }),
        )
    }

    fn new(me: i64) -> (State, UnboundedReceiver<Order>) {
        let (orders, given) = unbounded_channel();
        (State::new(me, orders), given)
    }

    /// Ann calls Ben, and her sound's on.
    fn calling() -> (State, UnboundedReceiver<Order>) {
        let (mut state, orders) = new(ANN);
        let them = Somebody { id: BEN, name: "ben".into() };
        let ours = offer("a", json!({})).call(ANN, Stage::Ringing, NOW);
        state.begin(Call { with: With::Person(them), ..ours });
        let (address, token) = Default::default();
        let (key, limit) = (Some(Zeroizing::new([0; 32])), Limit::NONE);
        let bits = tokio::sync::watch::channel(0).1;
        state.enter(Room { call: "a".into(), address, token, key, limit, bits });
        (state, orders)
    }

    /// Ben answers what rings.
    fn answered(offer: Offer) -> (State, UnboundedReceiver<Order>) {
        let (mut state, orders) = new(BEN);
        state.rings(offer, false, NOW);
        let call = state.call.clone().unwrap();
        assert!(call.is_offered());
        state.begin(Call { stage: Stage::Active, ..call });
        (state, orders)
    }

    fn stage(state: &State) -> Option<Stage> {
        state.call.as_ref().map(|call| call.stage)
    }

    fn said(state: &mut State) -> Option<String> {
        state.notice.take().map(|notice| notice.text(Language::English))
    }

    #[test]
    fn rings_until_somebody_answers_somewhere() {
        let (mut state, _orders) = new(BEN);
        state.rings(offer("a", json!({})), false, NOW);
        // Only one at a time.
        state.rings(offer("b", json!({})), false, NOW);
        assert!(state.is_at("a"));
        state.changed(&offer("a", json!({})), NOW);
        assert_eq!(stage(&state), Some(Stage::Ringing));
        state.changed(&active("a"), NOW);
        assert_eq!((stage(&state), said(&mut state)), (None, None));
        // Again with the same id, as from a recording.
        state.rings(offer("a", json!({})), true, NOW);
        assert_eq!(stage(&state), None);

        state.rings(in_group("g1", json!([ANN]), json!([BEN, 3])), false, NOW);
        state.changed(&in_group("g1", json!([ANN, 3]), json!([BEN])), NOW);
        assert_eq!(stage(&state), Some(Stage::Ringing));
        state.changed(&in_group("g1", json!([ANN, 3]), json!([])), NOW);
        assert_eq!(stage(&state), None);
        assert!(state.going.contains_key("g"));
    }

    #[test]
    fn is_timed_by_this_devices_clock() {
        let (mut state, _orders) = calling();
        state.changed(&active("a"), NOW);
        let call = state.call.unwrap();
        assert_eq!((call.stage, call.answered_at), (Stage::Active, Some(NOW - 2000)));
        assert_eq!(call.with, With::Person(Somebody { id: BEN, name: "ben".into() }));
    }

    #[test]
    fn says_why_its_over() {
        for (why, text) in [
            ("declined", Some("ben declined the call.")),
            ("missed", Some("ben didn't answer.")),
            ("ended", None),
        ] {
            let (mut state, mut orders) = calling();
            state.over("another", why);
            assert!(state.is_at("a"));
            state.over("a", why);
            assert_eq!((stage(&state), said(&mut state).as_deref()), (None, text));
            assert!(matches!(orders.try_recv(), Ok(Order::Enter(room)) if room.call == "a"));
            assert!(matches!(orders.try_recv(), Ok(Order::Leave)));
        }
        for (why, text) in [
            ("cancelled", Some("Missed call from ann.")),
            ("missed", Some("Missed call from ann.")),
            ("declined", None),
        ] {
            let (mut state, mut orders) = new(BEN);
            state.rings(offer("a", json!({})), false, NOW);
            state.over("a", why);
            assert_eq!(said(&mut state).as_deref(), text);
            assert!(orders.try_recv().is_err());
            let (mut state, _orders) = answered(offer("a", json!({})));
            state.over("a", why);
            assert_eq!(said(&mut state), None);
        }
        let there = || in_group("a", json!([ANN]), json!([BEN]));
        let (mut state, _orders) = new(BEN);
        state.rings(there(), false, NOW);
        state.over("a", "ended");
        assert_eq!(said(&mut state).as_deref(), Some("Missed a group call from ann."));
        // What was asked before it ended comes in after.
        state.changed(&there(), NOW);
        assert!(state.going.is_empty());
        let (mut state, _orders) = answered(there());
        state.over("a", "ended");
        assert_eq!(said(&mut state), None);
    }

    #[test]
    fn catches_up_with_what_was_missed() {
        let (mut state, _orders) = new(BEN);
        state.rings(offer("a", json!({})), false, NOW);
        state.compare(Some(&offer("a", json!({}))), NOW);
        assert_eq!(stage(&state), Some(Stage::Ringing));
        state.compare(Some(&active("a")), NOW);
        assert_eq!(stage(&state), None);
        assert!(state.finished.contains("a"));
        state.rings(offer("b", json!({})), false, NOW);
        state.compare(None, NOW);
        assert_eq!(stage(&state), None);

        // It was answered meanwhile.
        let (mut state, _orders) = calling();
        state.compare(Some(&offer("a", json!({}))), NOW);
        assert_eq!(stage(&state), Some(Stage::Ringing));
        state.compare(Some(&active("a")), NOW);
        assert_eq!(stage(&state), Some(Stage::Active));
        // The server's started again, and we talk on.
        state.compare(None, NOW);
        assert_eq!(stage(&state), Some(Stage::Active));
        // Now the room's gone too.
        state.room = None;
        state.compare(None, NOW);
        assert_eq!(stage(&state), None);

        // It rings nobody any more.
        let (mut state, _orders) = calling();
        state.compare(None, NOW);
        assert_eq!(stage(&state), None);
        // It's only being made: the server hasn't heard of it.
        let (mut state, _orders) = calling();
        state.room = None;
        state.compare(None, NOW);
        assert_eq!(stage(&state), Some(Stage::Ringing));
        state.call.as_mut().unwrap().stage = Stage::Connecting;
        state.compare(None, NOW);
        assert_eq!(stage(&state), Some(Stage::Connecting));
    }

    #[test]
    fn a_groups_call_is_told_of_with_the_group() {
        let (mut state, _orders) = new(BEN);
        let inside = |state: &State| state.going.get("g").map(|it| it.participants.clone());
        state.note("g", Some(in_group("a", json!([ANN]), json!([]))));
        assert_eq!(inside(&state), Some(vec![ANN]));
        // Heard since the server gave the group.
        state.changed(&in_group("a", json!([ANN, 3]), json!([])), NOW);
        state.note("g", Some(in_group("a", json!([ANN]), json!([]))));
        assert_eq!(inside(&state), Some(vec![ANN, 3]));
        state.over("a", "ended");
        state.note("g", Some(in_group("a", json!([ANN]), json!([]))));
        assert_eq!(inside(&state), None);
        state.note("g", Some(in_group("b", json!([ANN]), json!([]))));
        state.note("g", None);
        assert_eq!(inside(&state), None);
        // Another group's isn't this one's.
        state.note("h", Some(in_group("c", json!([ANN]), json!([]))));
        assert!(state.going.is_empty());
    }

    #[test]
    fn is_left_once_somebody_leaves_the_group() {
        let entry = |group: &str, kind: &str| {
            let record = json!({ "v": 1, "type": kind }).to_string();
            json!({ "group": { "id": group }, "entry": { "seq": 3, "record": record } })
        };
        let there = || in_group("a", json!([ANN]), json!([BEN]));
        let (state, _orders) = answered(there());
        for kind in ["remove", "leave"] {
            assert_eq!(state.is_left(&entry("g", kind)).as_deref(), Some("a"));
            assert_eq!(state.is_left(&entry("h", kind)), None);
        }
        assert_eq!(state.is_left(&entry("g", "add")), None);
        assert_eq!(state.is_left(&json!({ "group": { "id": "g" } })), None);
        // It only rings.
        let (mut state, _orders) = new(BEN);
        state.rings(there(), false, NOW);
        assert_eq!(state.is_left(&entry("g", "leave")), None);
        let (state, _orders) = answered(offer("a", json!({})));
        assert_eq!(state.is_left(&entry("g", "leave")), None);
    }
}
