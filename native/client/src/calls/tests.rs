//! Calls on a throwaway server, with today's app at the other end.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::timeout;

use super::*;
use crate::device::Keyring;
use crate::guilds::{Draft, VoiceSettings};
use crate::i18n::Language;
use crate::permissions::ChannelType;
use crate::server::{Live, Presence, wait_for};
use crate::throwaway::Throwaway;
use crate::throwaway::chats::Today;

const PASSWORD: &str = "correct horse";

/// The native app with somebody logged in, hearing the news.
struct Native {
    folder: PathBuf,
    session: Session,
    chats: Chats,
    calls: Calls,
    orders: UnboundedReceiver<Order>,
    news: UnboundedReceiver<News>,
    _live: Live,
}

impl Drop for Native {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn calls(
    folder: &std::path::Path,
    server: &Server,
    session: &Session,
) -> (Chats, Calls, UnboundedReceiver<Order>) {
    let device = Arc::new(Device::open(folder, &Keyring::None).unwrap());
    let chats = Chats::new(server, session, &device, (false, false)).unwrap();
    let (calls, orders) = Calls::new(&chats, &device, session).unwrap();
    (chats, calls, orders)
}

impl Native {
    fn new(throwaway: &Throwaway, username: &str) -> Self {
        let (server, session) = throwaway.log_in(username, PASSWORD).unwrap();
        let unique = format!("voicaw-calls-{username}-{}-{}", std::process::id(), throwaway.port);
        let folder = std::env::temp_dir().join(unique);
        let _ = fs::remove_dir_all(&folder);
        let (chats, calls, orders) = calls(&folder, &server, &session);
        let (live, news) = Live::start(&server, Presence::default());
        let mut native = Self { folder, session, chats, calls, orders, news, _live: live };
        native.hear("presence_snapshot");
        native
    }

    /// Everything until this has happened. Gives it.
    fn hear(&mut self, until: &str) -> News {
        wait_for(async {
            loop {
                let news = timeout(Duration::from_secs(10), self.news.recv()).await;
                let Ok(Some(news)) = news else { panic!("no {until}") };
                self.calls.hear(&news);
                if matches!(&news, News::Event { kind, .. } if kind == until) {
                    return news;
                }
            }
        })
    }

    /// Hears the news until it's so.
    #[track_caller]
    fn until(&mut self, what: &str, is_so: impl Fn(&Calls) -> bool) {
        let waiting = async {
            let mut changes = self.calls.changes();
            while !is_so(&self.calls) {
                tokio::select! {
                    _ = changes.changed() => {}
                    news = self.news.recv() => self.calls.hear(&news.unwrap()),
                }
            }
        };
        let waited = wait_for(async { timeout(Duration::from_secs(10), waiting).await });
        assert!(waited.is_ok(), "never {what}: {:?}, {:?}", self.said(), self.calls.now());
    }

    #[track_caller]
    fn until_stage(&mut self, stage: Option<Stage>) {
        let now = |calls: &Calls| calls.now().map(|call| call.stage);
        self.until(&format!("{stage:?}"), |calls| now(calls) == stage);
    }

    /// The room it's told to enter: which call, and its key.
    #[track_caller]
    fn enters(&mut self) -> Value {
        let order = wait_for(async { timeout(Duration::from_secs(10), self.orders.recv()).await });
        let Ok(Some(Order::Enter(room))) = order else {
            panic!("it doesn't enter: {:?}, {:?}", self.said(), self.calls.now())
        };
        assert_eq!(room.address, "ws://127.0.0.1:9");
        assert_eq!(room.token.split('.').count(), 3);
        // What the server has until an admin says otherwise.
        assert_eq!(room.limit, Limit::NONE);
        json!({ "call": room.call, "key": *room.key.unwrap() })
    }

    #[track_caller]
    fn enters_channel(&mut self, channel: i64) -> Room {
        let order = wait_for(async { timeout(Duration::from_secs(10), self.orders.recv()).await });
        let Ok(Some(Order::Enter(room))) = order else { panic!("{:?}", self.said()) };
        assert!(room.key.is_none());
        assert_eq!(room.call, format!("channel {channel}"));
        room
    }

    fn has_left(&mut self) -> bool {
        matches!(self.orders.try_recv(), Ok(Order::Leave))
    }

    fn person(&self, id: i64) -> Person {
        let people = wait_for(self.chats.people()).unwrap();
        people.into_iter().find(|person| person.id == id).unwrap()
    }

    fn hang_up(&self) {
        wait_for(self.calls.hang_up().unwrap()).unwrap();
    }

    fn said(&self) -> Option<String> {
        self.calls.read_notice(|notice| notice.text(Language::English))
    }

    fn befriend(&self, today: &mut Today) {
        let path = format!("friends/{}", today.id);
        wait_for(self.chats.server().ask(Method::PUT, path).done()).unwrap();
        today.does(json!(["befriend", self.session.account.id]));
    }
}

#[test]
fn with_somebody() {
    let throwaway = Throwaway::start();
    for name in ["ann", "ben"] {
        throwaway.register(name, PASSWORD);
    }
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let mut ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;

    // We call.
    ann.calls.start(ann.person(ben.id));
    let call = ann.calls.now().unwrap();
    assert!(call.is_ours && call.stage == Stage::Ringing && !call.is_offered());
    let entered = ann.enters();
    assert_eq!(entered["call"], call.id);
    assert_eq!(ben.does(json!(["answer"])), entered);
    ann.until_stage(Some(Stage::Active));
    let since = now() - ann.calls.now().unwrap().answered_at.unwrap();
    assert!((-1000..10_000).contains(&since), "{since}");
    ann.hang_up();
    assert!(ann.has_left() && ann.calls.now().is_none());
    assert_eq!(ben.does(json!(["current"])), Value::Null);

    // They're called, and don't want to.
    ann.calls.start(ann.person(ben.id));
    let entered = ann.enters();
    ben.does(json!(["decline", entered["call"]]));
    ann.until_stage(None);
    assert_eq!(ann.said().as_deref(), Some("ben declined the call."));
    assert!(ann.has_left());
    ann.calls.dismiss_notice();
    assert_eq!(ann.said(), None);

    // They call.
    let theirs = ben.does(json!(["call", me]));
    let ringing = ann.hear("call_incoming");
    let call = ann.calls.now().unwrap();
    assert!(call.is_offered() && call.caller == Somebody { id: ben.id, name: "ben".into() });
    ann.calls.answer();
    assert_eq!(ann.enters(), theirs);
    assert_eq!(ann.calls.now().unwrap().stage, Stage::Active);
    // One that's lost its room isn't over while the server has it.
    ann.calls.tell(&call.id, Told::Out(Ended::Lost));
    ben.does(json!(["hangUp", call.id]));
    ann.until_stage(None);
    assert_eq!((ann.said(), ann.has_left()), (None, false));

    // The server plays it again, now and after the app's started again.
    ann.calls.hear(&ringing);
    assert_eq!(ann.calls.now(), None);
    let server = ann.chats.server().clone();
    let (_, again, _orders) = calls(&ann.folder, &server, &ann.session);
    again.hear(&ringing);
    assert_eq!(again.now(), None);

    let theirs = ben.does(json!(["call", me]));
    ann.hear("call_incoming");
    ann.calls.decline();
    ann.until("declined", |calls| calls.now().is_none());
    ann.hear("call_end");
    assert_eq!((ann.said(), ben.does(json!(["current"]))), (None, Value::Null));
    assert_ne!(theirs["call"], Value::Null);
    ben.does(json!(["call", me]));
    ann.hear("call_incoming");
    let id = ann.calls.now().unwrap().id;
    ben.does(json!(["hangUp", id]));
    ann.until_stage(None);
    assert_eq!(ann.said().as_deref(), Some("Missed call from ben."));
}

#[test]
fn that_go_wrong() {
    let throwaway = Throwaway::start();
    for name in ["ann", "ben", "eve"] {
        throwaway.register(name, PASSWORD);
    }
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let mut ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    let people: Value = wait_for(ann.chats.server().get("dms-list").send()).unwrap();
    let people = people.as_array().unwrap();
    let person = |change: &dyn Fn(&mut Value)| {
        let mut ben = people.iter().find(|person| person["username"] == "ben").unwrap().clone();
        change(&mut ben);
        serde_json::from_value::<Person>(ben).unwrap()
    };
    let eve = people.iter().find(|person| person["username"] == "eve").unwrap();

    // Ben's key is another all at once.
    ann.chats.contacts().check([&person(&|_| {})]).unwrap();
    ann.calls.start(person(&|ben| {
        for key in ["identity_key", "encryption_key", "encryption_key_signature"] {
            ben[key] = eve[key].clone();
        }
    }));
    ann.until("refused", |calls| calls.now().is_none());
    let text = "ben's security key changed. Open your chat with them to review it.";
    assert_eq!(ann.said().as_deref(), Some(text));
    assert_eq!(ben.does(json!(["current"])), Value::Null);

    // The server says no.
    ann.calls.start(person(&|ben| ben["id"] = 1234.into()));
    ann.until("refused", |calls| calls.now().is_none());
    assert_eq!(ann.said().as_deref(), Some("User not found"));

    // Its room can't be entered: Ben isn't left waiting.
    ann.calls.start(person(&|_| {}));
    let id = ann.enters()["call"].as_str().unwrap().to_owned();
    assert_eq!(ann.said(), None);
    ann.calls.tell("another", Told::NotEntered);
    assert!(ann.calls.now().is_some());
    ann.calls.tell(&id, Told::NotEntered);
    assert_eq!((ann.calls.now(), ann.has_left()), (None, false));
    assert!(ann.said().is_some_and(|text| text.contains(' ')));
    ann.hear("call_end");
    assert_eq!(ben.does(json!(["current"])), Value::Null);

    // Somebody in it isn't encrypted.
    ann.calls.start(person(&|_| {}));
    let id = ann.enters()["call"].as_str().unwrap().to_owned();
    ann.calls.tell(&id, Told::Unencrypted);
    assert!(ann.calls.now().is_none() && ann.has_left());
    assert!(ann.said().unwrap().contains("wasn't end-to-end encrypted"));
    ann.hear("call_end");
    assert!(ann.said().is_some());

    // It's hung up before the server's answered: it doesn't ring on.
    ann.calls.start(person(&|_| {}));
    ann.calls.hang_up();
    sleep_until(|| ben.does(json!(["current"])).is_null());
    assert!(ann.calls.now().is_none() && ann.orders.try_recv().is_err());

    // Another of our devices has answered: that one's call goes on.
    let theirs = ben.does(json!(["call", me]));
    ann.hear("call_incoming");
    let mut other = throwaway.todays_app("ann", PASSWORD);
    assert_eq!(other.does(json!(["answer"])), theirs);
    ann.calls.answer();
    ann.until("refused", |calls| calls.now().is_none());
    assert_eq!(ben.does(json!(["current"])), theirs["call"]);
    ben.does(json!(["hangUp", theirs["call"]]));

    // It began while nobody was listening.
    let mut late = Native::new(&throwaway, "eve");
    let theirs = ben.does(json!(["call", late.session.account.id]));
    late.calls.catch_up();
    let is_there = |calls: &Calls| calls.now().is_some_and(|call| call.is_offered());
    late.until("ringing", is_there);
    assert_eq!(late.calls.now().unwrap().id, theirs["call"]);
    // And it isn't brought back by what was asked before.
    late.calls.decline();
    wait_for(late.calls.compare()).unwrap();
    assert_eq!(late.calls.now(), None);
}

fn sleep_until(mut is_so: impl FnMut() -> bool) {
    let mut left = 100;
    while !is_so() {
        left -= 1;
        assert!(left > 0, "it never is");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn in_a_group() {
    let throwaway = Throwaway::start();
    for name in ["ann", "ben", "cat", "dan"] {
        throwaway.register(name, PASSWORD);
    }
    let [mut ben, cat, dan] = ["ben", "cat", "dan"].map(|it| throwaway.todays_app(it, PASSWORD));
    let mut ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    let [mut cat, mut dan] = [cat, dan];
    for one in [&mut ben, &mut cat, &mut dan] {
        ann.befriend(one);
    }
    let others = [&ben, &cat].map(|one| ann.person(one.id)).into();
    let group = wait_for(ann.chats.new_group(others, "Us")).unwrap();
    let inside = |calls: &Calls| match calls.now().map(|call| call.with) {
        Some(With::Group { inside, .. }) => inside,
        _ => Vec::new(),
    };

    // We start it.
    ann.calls.start_in_group(&group);
    let entered = ann.enters();
    ann.until_stage(Some(Stage::Active));
    assert_eq!(ben.does(json!(["joinGroupCall", group])), entered);
    ann.until("two", |calls| inside(calls) == [me, ben.id]);
    assert_eq!(ann.calls.in_group(&group).unwrap().id, entered["call"]);
    // It goes on when somebody comes to the group, not when somebody leaves it.
    wait_for(ann.chats.add_to_group(&group, ann.person(dan.id))).unwrap();
    ann.hear("group_dm_update");
    assert!(ann.calls.now().is_some() && !ann.has_left());
    dan.does(json!(["leave", group]));
    ann.until_stage(None);
    let text = "Someone left the group, so this call wasn't private any more and you left it. Start a new call to carry on.";
    assert_eq!((ann.said().as_deref(), ann.has_left()), (Some(text), true));
    // It goes on without us.
    ann.until("one", |calls| {
        matches!(calls.in_group(&group).map(|call| call.with), Some(With::Group { inside, .. }) if inside == [ben.id])
    });
    // Dan never had its key, so it's as private as it was.
    ann.calls.start_in_group(&group);
    assert_eq!(ann.enters(), entered);
    ann.hang_up();
    ben.does(json!(["hangUp", entered["call"]]));
    ann.until("over", |calls| calls.in_group(&group).is_none());

    // They start it, and it rings here.
    ann.has_left();
    let theirs = ben.does(json!(["callGroup", group]));
    ann.hear("call_incoming");
    assert!(ann.calls.now().unwrap().is_offered());
    ann.calls.answer();
    assert_eq!(ann.enters(), theirs);
    ann.hang_up();
    // Somebody who has its key leaves: it isn't joined again.
    cat.does(json!(["leave", group]));
    ann.hear("group_dm_update");
    ann.calls.start_in_group(&group);
    ann.until_stage(None);
    let said = ann.said().unwrap();
    assert!(said.starts_with("Someone has left the group since this call started"), "{said}");
    ben.does(json!(["hangUp", theirs["call"]]));
    ann.until("over", |calls| calls.in_group(&group).is_none());

    // Two start one at once: the first one's it is.
    while ann.orders.try_recv().is_ok() {}
    let (_, unaware, mut orders) = calls(&ann.folder, ann.chats.server(), &ann.session);
    let theirs = ben.does(json!(["callGroup", group]));
    unaware.start_in_group(&group);
    let order = wait_for(async { timeout(Duration::from_secs(10), orders.recv()).await });
    let Ok(Some(Order::Enter(room))) = order else { panic!() };
    assert_eq!(json!({ "call": room.call, "key": *room.key.unwrap() }), theirs);

    // One that says it's from somebody else, or without its caller's signature.
    let News::Event { body: mut lie, .. } = ann.hear("call_incoming") else { panic!() };
    ann.calls.decline();
    wait_for(unaware.hang_up().unwrap()).unwrap();
    // One that nothing was heard of is told of with its group.
    let (chats, unaware, _orders) = calls(&ann.folder, ann.chats.server(), &ann.session);
    assert!(unaware.in_group(&group).is_none());
    wait_for(chats.open_group(&group)).unwrap();
    assert_eq!(unaware.in_group(&group).unwrap().id, theirs["call"]);
    let mut tell = |change: &dyn Fn(&mut Value)| {
        lie["call"]["id"] = encryption::uuid().into();
        change(&mut lie["call"]);
        let kind = "call_incoming".into();
        ann.calls.hear(&News::Event { kind, body: lie.clone() });
        ann.calls.answer();
        ann.until_stage(None);
        let said = ann.said().unwrap();
        ann.calls.dismiss_notice();
        said
    };
    let unverified =
        "This call couldn't be verified as coming from its caller, so it wasn't joined.";
    assert_eq!(tell(&|_| {}), unverified);
    assert_eq!(tell(&|call| call["caller_id"] = cat.id.into()), unverified);
    let joined_after = tell(&|call| call["key_epoch"] = 77.into());
    assert!(joined_after.starts_with("You joined the group after this call started"));
}

#[test]
fn voice_channels_are_joined_and_left() {
    use crate::guilds::{create_channel, create_guild};

    let throwaway = Throwaway::start();
    for name in ["ann", "ben"] {
        throwaway.register(name, PASSWORD);
    }
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let mut ann = Native::new(&throwaway, "ann");
    ann.befriend(&mut ben);
    let server = ann.chats.server().clone();
    let guild = wait_for(create_guild(&server, "Club")).unwrap()["id"].as_i64().unwrap();
    let [first, second] = ["Lounge", "Games"].map(|name| {
        let draft = Draft {
            name: name.into(),
            kind: ChannelType::Voice,
            topic: String::new(),
            category: None,
            nsfw: false,
            voice: VoiceSettings { bitrate: 96_000, ..VoiceSettings::default() },
        };
        wait_for(create_channel(&server, guild, &draft, None)).unwrap()
    });
    let is_in = |calls: &Calls| calls.channel().map(|it| (it.channel, it.is_lost));

    ann.calls.join_channel(guild, first);
    assert_eq!(is_in(&ann.calls), Some((first, false)));
    let room = ann.enters_channel(first);
    assert_eq!(*room.bits.borrow(), 96_000);
    ann.calls.tell(&room.call, Told::Entered);
    // Another bitrate, and one of another channel.
    let hears = |calls: &Calls, kind: &str, body: Value| {
        calls.hear(&News::Event { kind: kind.into(), body });
    };
    for (channel, bits) in [(first, 32_000), (second, 8_000)] {
        let body =
            json!({ "guildId": guild, "channelId": channel, "bitrate": bits, "moved": false });
        hears(&ann.calls, "guild_voice_channel", body);
    }
    assert_eq!(*room.bits.borrow(), 32_000);

    // It's lost: it's joined again by itself, and what comes of the one before counts no more.
    ann.calls.tell(&room.call, Told::Out(Ended::Lost));
    assert_eq!(is_in(&ann.calls), Some((first, true)));
    ann.enters_channel(first);
    ann.calls.tell(&room.call, Told::NotEntered);
    ann.enters_channel(first);
    ann.calls.tell(&room.call, Told::Entered);
    assert_eq!((is_in(&ann.calls), ann.said()), (Some((first, false)), None));

    // The channel goes to another region: she joins it there.
    let moved = json!({ "guildId": guild, "channelId": first, "bitrate": 32_000, "moved": true });
    hears(&ann.calls, "guild_voice_channel", moved);
    assert!(ann.has_left());
    let room = ann.enters_channel(first);
    ann.calls.tell(&room.call, Told::Entered);
    assert_eq!(is_in(&ann.calls), Some((first, false)));

    // Somebody moves her.
    let moved = json!({ "guildId": guild, "fromChannelId": first, "channelId": second });
    hears(&ann.calls, "guild_voice_move", moved.clone());
    assert!(ann.has_left());
    let room = ann.enters_channel(second);
    hears(&ann.calls, "guild_voice_move", moved);
    assert_eq!(is_in(&ann.calls), Some((second, false)));

    // A call takes its place, and the other way round.
    ann.calls.start(ann.person(ben.id));
    let call = ann.enters()["call"].clone();
    assert_eq!(is_in(&ann.calls), None);
    ann.calls.tell(&room.call, Told::Out(Ended::Removed));
    assert_eq!(ann.said(), None);
    assert!(ann.calls.now().is_some_and(|now| call == now.id.as_str()));
    ann.calls.join_channel(guild, first);
    assert_eq!(ann.calls.now(), None);
    assert!(ann.has_left());
    let room = ann.enters_channel(first);

    // Somebody takes her out.
    ann.calls.tell(&room.call, Told::Out(Ended::Removed));
    assert_eq!(is_in(&ann.calls), None);
    assert_eq!(ann.said().as_deref(), Some("You were disconnected from voice."));
    // There's no such channel.
    ann.calls.join_channel(guild, 1234);
    ann.until("refused", |calls| calls.channel().is_none());
    assert_eq!(ann.said().as_deref(), Some("Channel not found"));
    assert!(ann.calls.leave_channel().is_none());
}
