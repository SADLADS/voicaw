use serde_json::{Value, json};

use super::*;

const ME: i64 = 1;
const NOW: i64 = 1000;

fn news(kind: &str, body: Value) -> News {
    News::Event { kind: kind.to_owned(), body }
}

/// Somebody else's group with `others` in it.
fn group(id: &str, others: &[i64], last_timestamp: i64, unread: u64) -> Value {
    let names = ["ann", "ben", "cat", "dan", "eve"];
    let name = |id: i64| names.get(id as usize - 1).copied().unwrap_or("robot");
    let member = |id: &i64| json!({ "id": id, "username": name(*id) });
    let members: Vec<_> = [ME].iter().chain(others).map(member).collect();
    json!({
        "id": id, "owner_id": others.first(), "members": members, "last_timestamp": last_timestamp,
        "unread": unread, "last_unread_sender_id": others.first(), "last_unread_timestamp": last_timestamp,
        // Anybody could have written it.
        "name": "not to be believed",
    })
}

/// Friends with 2, written with 3 and 4, and 5 is only there.
fn directory() -> Directory {
    let mut directory = Directory::new(ME);
    let mut take = |list, answer: Value| directory.take(list, &answer, Kept(false));
    take(
        List::People,
        json!([
            { "id": 3, "username": "cat", "display_name": "Cat", "last_timestamp": 90, "status": "idle" },
            { "id": 4, "username": "dan", "display_name": "", "last_timestamp": 50, "last_online": 700 },
            { "id": 2, "username": "ben", "last_timestamp": null, "status": "online" },
            { "id": 5, "username": "eve", "last_timestamp": null },
        ]),
    );
    take(
        List::Friends,
        json!({ "friends": [{ "id": 2, "since": 1 }], "incoming": [], "outgoing": [] }),
    );
    take(List::Groups, json!([group("g", &[2, 3], 90, 0), group("old", &[4], 10, 2)]));
    let bot = json!({ "id": 9, "username": "robot", "bot": 1 });
    take(
        List::Bots,
        json!([{ "id": 7, "bot_id": 9, "last_timestamp": 60, "unread": 0, "bot": bot }]),
    );
    take(List::Unread, json!([{ "from_user_id": 4, "count": 3, "last_timestamp": 50 }]));
    directory
}

fn routes(directory: &Directory) -> Vec<Route> {
    directory.conversations(NOW).into_iter().map(|line| line.route).collect()
}

fn a_group(id: &str) -> Route {
    Route::Group(id.to_owned())
}

#[test]
fn lists_who_is_talked_to() {
    use Route::{Bot, Direct};
    let mut directory = directory();
    let all = [a_group("g"), Direct(3), Bot(7), Direct(4), a_group("old"), Direct(2)];
    assert_eq!(routes(&directory), all);
    let dots = directory.conversations(NOW).into_iter().filter(Conversation::has_dot);
    assert_eq!(dots.map(|line| line.route).collect::<Vec<_>>(), [Direct(4), a_group("old")]);
    // Somebody who isn't a friend is there while they're open.
    directory.open(Some(Direct(5)));
    assert_eq!(routes(&directory).last(), Some(&Direct(5)));
    directory.open(None);

    // The first message with somebody, and one that's older than what's known.
    let message = |from, to, at| {
        news(
            "new_dm",
            json!({ "message": { "sender_id": from, "recipient_id": to, "timestamp": at } }),
        )
    };
    assert_eq!(directory.hear(&message(ME, 5, 80)), [After::Ask(List::Unread)]);
    directory.hear(&message(3, ME, 70));
    let all = [a_group("g"), Direct(3), Direct(5), Bot(7), Direct(4), a_group("old"), Direct(2)];
    assert_eq!(routes(&directory), all);
    assert_eq!(directory.first(), Direct(3));
    // Somebody new.
    let after = directory.hear(&message(6, ME, 95));
    assert_eq!(after, [After::Ask(List::Unread), After::Ask(List::People)]);
    // One's own notes aren't in it.
    assert_eq!(directory.hear(&message(ME, ME, 99)), [After::Ask(List::Unread)]);
}

#[test]
fn pins_and_mutes() {
    use Route::{Bot, Direct};
    let mut directory = directory();
    let setting = |kind, target, pinned_at: Option<i64>, muted, until: Option<i64>| json!({ "kind": kind, "target": target, "pinned_at": pinned_at, "muted": muted, "mute_until": until });
    let all = json!([
        setting("group", "old", Some(20), true, Some(NOW + 10)),
        setting("dm", "4", Some(10), false, None),
        setting("bot", "7", None, true, None),
    ]);
    directory.take(List::Settings, &all, Kept(false));
    let rest = [Direct(4), a_group("old"), a_group("g"), Direct(3), Bot(7), Direct(2)];
    assert_eq!(routes(&directory), rest);
    let lines = directory.conversations(NOW);
    assert!(lines[0].is_pinned && !lines[0].is_muted && lines[0].has_dot());
    assert!(lines[1].is_pinned && lines[1].is_muted && !lines[1].has_dot());
    assert_eq!(directory.next_unmuted(NOW), Some(NOW + 10));
    let unread = |directory: &Directory, now| {
        let all = directory.unread_chats(now).into_iter();
        all.map(|unread| (unread.route, unread.from, unread.count)).collect::<Vec<_>>()
    };
    assert_eq!(unread(&directory, NOW), [(Direct(4), 4, 3)]);
    // It runs out by itself.
    assert_eq!(unread(&directory, NOW + 10), [(Direct(4), 4, 3), (a_group("old"), 4, 2)]);
    assert!(directory.conversations(NOW + 10)[1].has_dot());
    assert_eq!(directory.next_unmuted(NOW + 10), None);
    // Changed on another device.
    let changed = json!({ "setting": setting("dm", "4", None, false, None) });
    directory.hear(&news("conversation_settings", changed));
    assert_eq!(routes(&directory)[0], a_group("old"));
}

#[test]
fn knows_who_is_here() {
    let mut directory = directory();
    let all = |directory: &Directory| [2, 3, 4].map(|id| directory.status(id));
    assert_eq!(all(&directory), [Status::Online, Status::Idle, Status::Offline]);
    assert_eq!(directory.last_online(4), Some(700));
    let doing = json!({ "4": [{ "name": "Hades", "type": 0, "start": 5 }, "odd"], "3": [] });
    let here =
        json!({ "statuses": { "4": "mobile", "2": "newer than this" }, "activities": doing });
    // Whatever came before may have been missed.
    assert_eq!(directory.hear(&news("presence_snapshot", here)), List::ALL.map(After::Ask));
    assert_eq!(all(&directory), [Status::Offline, Status::Offline, Status::Mobile]);
    assert_eq!(directory.activities(4)[0].name.as_deref(), Some("Hades"));
    assert!(directory.activities(4).len() == 1 && directory.activities(3).is_empty());
    let left = json!({ "userId": "4", "status": "offline", "lastOnline": 900 });
    directory.hear(&news("user_status", left));
    assert_eq!((directory.status(4), directory.last_online(4)), (Status::Offline, Some(900)));
    directory.hear(&news("user_activities", json!({ "userId": "4", "activities": [] })));
    assert!(directory.activities(4).is_empty());

    // Who was here when the server could last be reached isn't now.
    let mut away = Directory::new(ME);
    let people = json!([{ "id": 2, "username": "ben", "status": "online" }]);
    away.take(List::People, &people, Kept(true));
    assert_eq!((away.status(2), away.name(2)), (Status::Offline, "ben"));
}

#[test]
fn knows_what_they_call_themselves() {
    let mut directory = directory();
    let names = [2, 3, 4, 9, 77].map(|id| directory.name(id).to_owned());
    assert_eq!(names, ["ben", "Cat", "dan", "robot", ""]);
    assert!(directory.profile(9).unwrap().is_bot && !directory.profile(2).unwrap().is_bot);
    let new = json!({ "user": { "id": 3, "display_name": null, "custom_status": "asleep", "banner_color": 255 } });
    directory.hear(&news("user_profile", new));
    let cat = directory.profile(3).unwrap();
    assert_eq!((cat.name(), cat.custom_status.as_deref()), ("cat", Some("asleep")));
    // What's left out stays.
    directory.meet(&json!({ "id": 3, "username": "kit" }));
    let cat = directory.profile(3).unwrap();
    assert_eq!((cat.name(), cat.banner_color), ("kit", Some(255)));
}

#[test]
fn follows_groups() {
    let mut directory = directory();
    let title = |directory: &Directory, id| {
        directory.group_title(directory.group(id).unwrap(), Language::English)
    };
    assert_eq!(title(&directory, "g"), "ben, Cat");
    let message = |from: i64, system: Value, content: Value| {
        let message =
            json!({ "sender_id": from, "timestamp": 200, "system": system, "content": content });
        news("group_dm_message_new", json!({ "groupId": "g", "message": message }))
    };
    let unread = |directory: &Directory| directory.group("g").unwrap().unread;
    directory.hear(&message(3, Value::Null, "v1.x".into()));
    assert_eq!(unread(&directory), 1);
    assert_eq!(directory.unread_chats(NOW)[0].from, 3);
    // Our own, and a call that we were in, are no news; one that we missed is.
    let call = |joined: &[i64]| {
        let call = json!({ "v": 1, "outcome": "ended", "duration": 5, "joined": joined });
        message(3, "call".into(), call.to_string().into())
    };
    directory.hear(&message(ME, Value::Null, "v1.x".into()));
    directory.hear(&call(&[3, ME]));
    assert_eq!(unread(&directory), 1);
    directory.hear(&call(&[2, 3]));
    assert_eq!(unread(&directory), 2);
    // Read on another device, up to somewhere, or all.
    let read = |all| news("group_dm_read", json!({ "groupId": "g", "allRead": all }));
    assert_eq!(directory.hear(&read(false)), [After::Ask(List::Groups)]);
    assert!(directory.hear(&read(true)).is_empty() && unread(&directory) == 0);
    // What comes while it's open is read there.
    directory.open(Some(a_group("g")));
    directory.hear(&message(3, Value::Null, "v1.x".into()));
    assert_eq!(unread(&directory), 0);

    directory.hear(&news("group_dm_add", json!({ "group": group("new", &[2, 3, 4, 5, 9], 5, 0) })));
    assert_eq!(title(&directory, "new"), "ben, Cat, dan and 2 more");
    directory.hear(&news("group_dm_update", json!({ "group": group("new", &[], 5, 0) })));
    assert_eq!(title(&directory, "new"), "Just you");
    let epoch = news("group_dm_epoch", json!({ "groupId": "g" }));
    assert_eq!(directory.hear(&epoch), [After::OpenGroup("g".into())]);
    let gone = news("group_dm_remove", json!({ "groupId": "g" }));
    assert_eq!(directory.hear(&gone), [After::Gone(a_group("g"))]);
    assert!(directory.group("g").is_none());
}

#[test]
fn names_groups_by_what_only_members_read() {
    let mut directory = directory();
    let mut named = group("g", &[2], 90, 0);
    named["name_version"] = 2.into();
    directory.put_group(&named);
    let wanted = |directory: &Directory| {
        directory.unread_looks().into_iter().map(|row| row.id).collect::<Vec<_>>()
    };
    assert_eq!(wanted(&directory), ["g", "old"]);
    let row = directory.group("g").unwrap().clone();
    directory.set_look(&row, Some(("Climbing".into(), None)));
    let title = |directory: &Directory| {
        directory.group_title(directory.group("g").unwrap(), Language::English)
    };
    assert_eq!((title(&directory), wanted(&directory)), ("Climbing".into(), vec!["old".into()]));
    named["name_version"] = 3.into();
    directory.put_group(&named);
    // The old name stays until there's the new one, and if that can't be read. An older one that took longer is no use.
    let newer = directory.group("g").unwrap().clone();
    assert_eq!((title(&directory), wanted(&directory).len()), ("Climbing".into(), 2));
    directory.set_look(&newer, None);
    directory.set_look(&row, Some(("Older".into(), None)));
    assert_eq!((title(&directory), wanted(&directory).len()), ("Climbing".into(), 1));
}

#[test]
fn follows_bots() {
    let mut directory = directory();
    let message = |dm: i64| {
        let message = json!({ "sender_id": 9, "timestamp": 300 });
        news("bot_dm_message_new", json!({ "dmId": dm, "message": message }))
    };
    directory.hear(&message(7));
    assert_eq!(directory.unread_chats(NOW)[0].route, Route::Bot(7));
    assert_eq!(directory.hear(&message(8)), [After::Ask(List::Bots)]);
    directory.hear(&news("bot_dm_read", json!({ "dmId": 7 })));
    assert_eq!(directory.bot(7).unwrap().unread, 0);
    let gone = news("bot_dm_delete", json!({ "dmId": 7 }));
    assert_eq!(directory.hear(&gone), [After::Gone(Route::Bot(7))]);
    assert!(directory.bot(7).is_none());
}

#[test]
fn follows_friends_and_blocks() {
    let mut directory = directory();
    let request = |id| json!([{ "id": id, "created_at": 1 }]);
    let lists =
        json!({ "friends": [], "incoming": request(3), "outgoing": request(4), "admin": true });
    directory.hear(&news("friends", lists));
    let friends = directory.friends();
    let relations = [2, 3, 4].map(|id| friends.relation(id));
    assert_eq!(relations, [None, Some(Relation::Incoming), Some(Relation::Outgoing)]);
    assert!(friends.is_admin);
    let webhook = json!({ "id": 5, "name": "news", "guild_id": 1, "guild_name": "Club" });
    directory.hear(&news("blocks", json!({ "blocked": [3], "webhooks": [webhook] })));
    assert!(directory.is_blocked(3) && !directory.is_blocked(2));
    assert_eq!(directory.blocked_webhooks()[0].guild_name.as_deref(), Some("Club"));
}

/// With the real server, and today's app as the other.
#[cfg(target_os = "linux")]
#[test]
fn a_server_tells_the_same() {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::time::timeout;

    use crate::chat::Chats;
    use crate::device::{Device, Keyring};
    use crate::reports::{Reported, report};
    use crate::server::{Live, Presence, wait_for};
    use crate::throwaway::Throwaway;

    const PASSWORD: &str = "correct horse";
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    throwaway.register("ben", PASSWORD);
    let (server, session) = throwaway.log_in("ann", PASSWORD).unwrap();
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let (me, ben_id) = (session.account.id, ben.id);
    let folder = std::env::temp_dir().join(format!("voicaw-directory-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let device = Arc::new(Device::open(&folder, &Keyring::None).unwrap());
    let chats = Chats::new(&server, &session, &device, (true, true)).unwrap();
    let mut directory = Directory::new(me);
    let ask_all = |directory: &mut Directory, was_kept: bool| {
        for list in List::ALL {
            if was_kept && list == List::Bots {
                assert!(wait_for(list.ask(&chats)).is_err());
                continue;
            }
            let (answer, kept) = wait_for(list.ask(&chats)).unwrap();
            assert_eq!(kept, Kept(was_kept), "{list:?}");
            directory.take(list, &answer, kept);
        }
    };
    ask_all(&mut directory, false);
    assert_eq!((directory.name(me), directory.name(ben_id)), ("ann", "ben"));
    assert_eq!((directory.first(), directory.conversations(NOW).len()), (Route::Friends, 0));

    let (_live, mut news) = Live::start(&server, Presence::default());
    let mut hear = |directory: &mut Directory, until: &str| {
        wait_for(async {
            loop {
                let one = timeout(Duration::from_secs(10), news.recv()).await;
                let one = one.ok().flatten().unwrap_or_else(|| panic!("no {until}"));
                directory.hear(&one);
                if matches!(&one, News::Event { kind, .. } if kind == until) {
                    return;
                }
            }
        });
    };
    hear(&mut directory, "presence_snapshot");
    assert_eq!(directory.status(me), Status::Online);

    let (asked, lists) = wait_for(add_friend_by_name(&server, "Ben")).unwrap();
    directory.take(List::Friends, &lists, Kept(false));
    assert_eq!(asked, Asked::Requested);
    assert_eq!(directory.friends().relation(ben_id), Some(Relation::Outgoing));
    hear(&mut directory, "friends");
    ben.does(json!(["befriend", me]));
    hear(&mut directory, "friends");
    assert_eq!(directory.friends().relation(ben_id), Some(Relation::Friend));
    assert_eq!(routes(&directory), [Route::Direct(ben_id)]);
    assert_eq!(wait_for(add_friend(&server, ben_id)).unwrap().0, Asked::Friends);
    let nobody = wait_for(add_friend_by_name(&server, "nobody")).unwrap_err();
    assert_eq!(nobody.code(), Some("not_found"));
    wait_for(report(&server, &Reported::Person(ben_id), "spam", " Too much ")).unwrap();
    assert!(wait_for(report(&server, &Reported::Person(ben_id), "dull", "")).is_err());

    let route = Route::Direct(ben_id);
    for (change, is_pinned, is_muted) in [
        (Change::Pin(true), true, false),
        (Change::Mute(Some(900)), true, true),
        (Change::Pin(false), false, true),
        (Change::Mute(None), false, true),
        (Change::Unmute, false, false),
    ] {
        let answer = wait_for(change_setting(&server, &route, change)).unwrap();
        directory.take_setting(&answer);
        let now = jiff::Timestamp::now().as_second();
        let line = &directory.conversations(now)[0];
        assert_eq!((line.is_pinned, line.is_muted), (is_pinned, is_muted), "{change:?}");
        assert_eq!(
            directory.next_unmuted(now).is_some(),
            change == Change::Mute(Some(900)) || change == Change::Pin(false)
        );
    }

    ben.does(json!(["write", me, "hello"]));
    hear(&mut directory, "new_dm");
    ask_all(&mut directory, false);
    assert_eq!((directory.conversations(NOW)[0].unread, directory.first()), (1, route.clone()));
    wait_for(mark_read(&server, &route)).unwrap();
    hear(&mut directory, "dm_read");
    assert_eq!(directory.conversations(NOW)[0].unread, 0);

    let lists = wait_for(set_blocked(&server, ben_id, true)).unwrap();
    directory.take(List::Blocks, &lists, Kept(false));
    assert!(directory.is_blocked(ben_id));
    hear(&mut directory, "friends");
    assert_eq!(directory.friends().relation(ben_id), None);
    let lists = wait_for(set_blocked(&server, ben_id, false)).unwrap();
    directory.take(List::Blocks, &lists, Kept(false));
    assert!(!directory.is_blocked(ben_id));
    wait_for(add_friend(&server, ben_id)).unwrap();
    let lists = wait_for(remove_friend(&server, ben_id)).unwrap();
    directory.take(List::Friends, &lists, Kept(false));
    assert_eq!(directory.friends().relation(ben_id), None);

    // Without the server it's as it last was, but nobody's here.
    ask_all(&mut directory, false);
    drop(throwaway);
    let mut away = Directory::new(me);
    ask_all(&mut away, true);
    assert_eq!((away.name(ben_id), away.first()), ("ben", route));
    assert_eq!(away.status(ben_id), Status::Offline);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_message_can_go_on_to_whoever_can_be_written_to() {
    let mut directory = directory();
    let all = [Route::Direct(3), a_group("g"), Route::Direct(4), a_group("old"), Route::Direct(2)];
    assert_eq!(directory.destinations(), all);
    let faces = directory.faces();
    directory.hear(&news("blocks", json!({ "blocked": [3], "webhooks": [] })));
    directory.meet(&json!({ "id": 4, "deleted_at": 900 }));
    assert_eq!(directory.destinations(), [a_group("g"), a_group("old"), Route::Direct(2)]);
    assert_eq!(directory.faces(), faces + 2);
    // Nothing that wasn't known.
    directory.meet(&json!({ "id": 4, "deleted_at": 900 }));
    assert_eq!(directory.faces(), faces + 2);
}

#[test]
fn says_what_somebody_is_doing_in_a_line() {
    let line = |activity: Value| {
        let activity: Activity = serde_json::from_value(activity).unwrap();
        let pieces = activity.line(Language::English);
        pieces.iter().map(|it| format!("{}{}", it.tag.unwrap_or(""), it.text)).collect::<String>()
    };
    assert_eq!(line(json!({ "name": "Hades" })), "Playing bHades");
    assert_eq!(line(json!({ "name": null, "type": 5 })), "Competing in ba game");
    assert_eq!(line(json!({ "name": "x", "type": 4, "state": "Hello" })), "Hello");
    let music = json!({ "name": "Feishin", "type": 2, "details": "", "state": "Somebody", "statusShows": "state" });
    assert_eq!(line(music), "bSomebody");
    let without = json!({ "name": "Feishin", "type": 2, "statusShows": "details" });
    assert_eq!(line(without), "Listening to bFeishin");
}

#[test]
fn a_card_says_what_they_do() {
    use crate::i18n::Language::English;

    let read = |said: Value| serde_json::from_value::<Activity>(said).unwrap();
    let time = |said: Value| read(said).time(100_000_000, English);
    assert_eq!(time(json!({ "start": 99_990_000 })).as_deref(), Some("0:10 elapsed"));
    assert_eq!(time(json!({ "start": 96_278_000 })).as_deref(), Some("1:02:02 elapsed"));
    let song = json!({ "start": 99_000_000, "end": 100_245_000 });
    assert_eq!(time(song).as_deref(), Some("4:05 left"));
    // Over, or not begun.
    let over = json!({ "start": 99_000_000, "end": 99_500_000 });
    assert_eq!(time(over).as_deref(), Some("16:40 elapsed"));
    assert_eq!((time(json!({ "start": 100_000_001 })), time(json!({}))), (None, None));

    let state = |said: Value| read(said).state_and_party(English);
    let match_of = json!({ "state": "In a match", "partySize": 2, "partyMax": 4 });
    assert_eq!(state(match_of).as_deref(), Some("In a match (2 of 4)"));
    assert_eq!(state(json!({ "partyMax": 4 })).as_deref(), Some("(0 of 4)"));
    assert_eq!((state(json!({ "state": "", "partyMax": 0 })), state(json!({}))), (None, None));
    assert_eq!(read(json!({ "type": 4 })).heading(), None);
    assert_eq!(read(json!({ "type": 99 })).heading(), Some("activities.headingPlaying"));
    assert_eq!(read(json!({ "name": "" })).called(English), "a game");
}

#[test]
fn friends_are_listed_by_who_they_are() {
    let mut directory = directory();
    let lists = json!({
        "friends": [{ "id": 4 }, { "id": 3 }, { "id": 2 }], "incoming": [{ "id": 5, "created_at": 9 }],
        "outgoing": [{ "id": 9, "created_at": 8 }], "admin": true,
    });
    directory.take(List::Friends, &lists, Kept(false));
    let (friend, incoming) = (Some(Relation::Friend), Some(Relation::Incoming));
    // 4 isn't here. By name, whatever the case: ben, Cat, dan.
    assert_eq!(directory.among(Among::Online), [(2, friend), (3, friend)]);
    assert_eq!(directory.among(Among::All), [(2, friend), (3, friend), (4, friend)]);
    let pending = [(5, incoming), (9, Some(Relation::Outgoing))];
    assert_eq!(directory.among(Among::Pending), pending);
    let everyone = [(2, friend), (3, friend), (4, friend), (5, incoming)];
    assert_eq!(directory.among(Among::Everyone), everyone);
    assert!(directory.is_called(3, "ca") && !directory.is_called(3, "ben"));
    assert!(!directory.is_called(77, ""));
}

#[test]
fn what_is_open_is_only_read_while_the_app_is_in_front() {
    let mut directory = directory();
    let group = news(
        "group_dm_message_new",
        json!({ "groupId": "g", "message": { "sender_id": 3, "timestamp": 200, "system": null, "content": "v1.x" } }),
    );
    let bot = news(
        "bot_dm_message_new",
        json!({ "dmId": 7, "message": { "sender_id": 9, "timestamp": 300 } }),
    );
    let line = |directory: &Directory, route: &Route| {
        let found = directory.conversations(NOW).into_iter().find(|line| line.route == *route);
        found.map(|line| (line.is_open, line.unread, line.has_dot()))
    };
    for (route, message) in [(a_group("g"), &group), (Route::Bot(7), &bot)] {
        directory.open(Some(route.clone()));
        directory.hear(message);
        assert_eq!(line(&directory, &route), Some((true, 0, false)));
        directory.set_in_front(false);
        directory.hear(message);
        assert_eq!(line(&directory, &route), Some((true, 1, true)));
        directory.set_in_front(true);
        assert_eq!(line(&directory, &route), Some((true, 0, false)));
    }
}
