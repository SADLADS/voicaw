use serde_json::{Value, json};

use super::*;
use crate::permissions::Permissions;

const ME: i64 = 1;
const NOW: i64 = 1000;

fn news(kind: &str, body: Value) -> News {
    News::Event { kind: kind.to_owned(), body }
}

/// Two guilds, with 2 in a voice channel of the first.
fn guilds() -> Guilds {
    let mut guilds = Guilds::new(ME);
    let answer = json!([
        { "id": 5, "name": "Alpha", "owner": 1, "icon_version": 0, "created_at": 1, "voice": { "50": [2] }, "streams": [] },
        { "id": 6, "name": "Beta", "owner": 2, "icon_version": 3, "created_at": null, "voice": {},
          "streams": [{ "user_id": 9, "channel_id": 60, "channel_name": "lounge" }] },
    ]);
    guilds.take(List::Guilds, &answer);
    guilds
}

fn channel(id: i64, kind: &str, category: Option<i64>, more: &Value) -> Value {
    let mut channel = json!({
        "id": id, "name": format!("c{id}"), "type": kind, "category_id": category, "topic": null,
        "position": id, "my_permissions": Permissions::EVERYONE,
    });
    channel.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
    channel
}

/// The first guild with these in it.
fn alpha(channels: &[Value], threads: &[Value]) -> Value {
    let category = |id: i64| json!({ "id": id, "name": "", "position": id, "my_permissions": 1 });
    json!({
        "id": 5, "name": "Alpha", "owner": 1, "icon_version": 0, "categories": [category(9), category(10)],
        "channels": channels, "threads": threads, "my_permissions": 1, "my_role_ids": [], "my_notify_level": "all",
        "roles": [{ "id": 3, "name": "@everyone", "position": 0, "color": null, "is_everyone": 1 }],
    })
}

fn voice(guild: i64, channel: i64, who: i64, state: &Value) -> News {
    let body = json!({ "guildId": guild, "channelId": channel, "userId": who, "state": state });
    news("guild_voice_state", body)
}

fn message(guild: i64, channel: i64, from: i64) -> News {
    let message = json!({ "id": 1, "channel_id": channel, "sender_id": from });
    news("guild_message_new", json!({ "guildId": guild, "message": message }))
}

fn told(guilds: &Guilds, now: i64) -> Vec<i64> {
    guilds.news(now).map(|unread| unread.channel).collect()
}

#[test]
fn as_todays_app_has_it() {
    // Made by vectors/guilds.mjs.
    let today = include_str!("../../../vectors/data/guilds.json");
    let today: Value = serde_json::from_str(today).unwrap();
    for case in today["initials"].as_array().unwrap() {
        let guild = json!({ "id": 1, "name": case[0], "owner": 1 });
        assert_eq!(Guild::deserialize(guild).unwrap().initials(), case[1].as_str().unwrap());
    }
    for case in today["layouts"].as_array().unwrap() {
        let layout = Layout::read(&case["guild"]).unwrap();
        assert_eq!(layout.channels.len(), case["guild"]["channels"].as_array().unwrap().len());
        let ids = |group: &Group| group.channels.iter().map(|it| it.id).collect::<Vec<_>>();
        let grouped = layout.grouped();
        let grouped = grouped.iter().map(|it| (it.category.map(|category| category.id), ids(it)));
        assert_eq!(json!(grouped.collect::<Vec<_>>()), case["grouped"]);
        assert_eq!(json!(layout.first(None).map(|channel| channel.id)), case["first"]);
        // Wherever they were last, whatever kind it is.
        for channel in &layout.channels {
            assert_eq!(layout.first(Some(channel.id)), Some(channel));
        }
        assert_eq!(json!(layout.first(Some(404)).map(|channel| channel.id)), case["first"]);
    }
}

#[test]
fn knows_who_is_in_voice_in_every_guild() {
    let mut guilds = guilds();
    let talking = |guilds: &Guilds| [5, 6].map(|guild| guilds.talking(guild));
    assert_eq!(talking(&guilds), [Some(Talking::Others), None]);
    let here = |who: i64| json!({ "user_id": who });
    guilds.hear(&voice(6, 60, 1, &here(1)));
    assert_eq!(talking(&guilds), [Some(Talking::Others), Some(Talking::Us)]);
    // From one channel to the next, and away.
    guilds.hear(&voice(5, 50, 2, &Value::Null));
    guilds.hear(&voice(5, 51, 2, &here(2)));
    assert_eq!(guilds.talking(5), Some(Talking::Others));
    guilds.hear(&voice(5, 51, 2, &Value::Null));
    assert_eq!(talking(&guilds), [None, Some(Talking::Us)]);

    // What's in a guild says who's there as well.
    let inside = json!({ "voice": [{ "user_id": 2, "self_mute": true }, { "user_id": 3 }] });
    let channels = [channel(50, "voice", None, &inside), channel(51, "voice", None, &json!({}))];
    guilds.put(&alpha(&channels, &[]));
    assert_eq!(guilds.talking(5), Some(Talking::Others));
    let who = |guilds: &Guilds, channel| {
        let channel = guilds.layout(5).unwrap().channel(channel).unwrap();
        channel.voice.iter().map(|it| (it.user_id, it.self_mute)).collect::<Vec<_>>()
    };
    // Changed where they are, come at the end, and moved.
    guilds.hear(&voice(5, 50, 2, &here(2)));
    guilds.hear(&voice(5, 50, 1, &here(1)));
    assert_eq!(who(&guilds, 50), [(2, false), (3, false), (1, false)]);
    guilds.hear(&voice(5, 51, 3, &here(3)));
    assert_eq!(
        (who(&guilds, 50), who(&guilds, 51)),
        (vec![(2, false), (1, false)], vec![(3, false)])
    );
}

#[test]
fn knows_who_shares_their_screen() {
    let mut guilds = guilds();
    let stream = |guilds: &Guilds, who| {
        guilds.stream_of(who).map(|it| (it.guild, it.channel, it.channel_name.clone()))
    };
    let lounge = Some((6, 60, "lounge".to_owned()));
    assert_eq!(stream(&guilds, 9), lounge);
    let sharing = json!({ "user_id": 9, "self_stream": true });
    // They leave a channel of another guild, and what's told without the channel's name keeps it.
    guilds.hear(&voice(5, 50, 9, &Value::Null));
    guilds.hear(&voice(6, 60, 9, &sharing));
    assert_eq!(stream(&guilds, 9), lounge);
    guilds.hear(&voice(6, 60, 9, &json!({ "user_id": 9 })));
    assert_eq!(stream(&guilds, 9), None);
    let inside = json!({ "voice": [{ "user_id": 2, "self_stream": true }] });
    guilds.put(&alpha(&[channel(50, "voice", None, &inside)], &[]));
    assert_eq!(stream(&guilds, 2), Some((5, 50, "c50".to_owned())));
    guilds.put(&alpha(&[], &[]));
    assert_eq!(stream(&guilds, 2), None);
}

#[test]
fn asks_again_for_what_was_missed() {
    let mut guilds = guilds();
    let after = guilds.hear(&news("presence_snapshot", json!({})));
    assert_eq!(after, List::ALL.map(After::Ask));
    guilds.put(&alpha(&[], &[]));
    let after = guilds.hear(&news("presence_snapshot", json!({})));
    assert_eq!(after.last(), Some(&After::AskGuild(5)));
    // The emoji of a guild that's just been joined weren't among the others.
    let gamma = json!({ "id": 7, "name": "Gamma", "owner": 3, "icon_version": 0 });
    let add = |guilds: &mut Guilds| guilds.hear(&news("guild_add", json!({ "guild": gamma })));
    assert_eq!(add(&mut guilds), [After::Ask(List::Emoji)]);
    assert_eq!(add(&mut guilds), []);
    assert!(guilds.guild(7).is_some() && guilds.layout(7).is_none());

    let blob = json!({ "id": 70, "guild_id": 7, "name": "blob", "animated": 1 });
    guilds.take(List::Emoji, &json!([blob]));
    assert!(guilds.emoji(7)[0].animated);
    guilds.hear(&news("guild_emojis_update", json!({ "guildId": 7, "emojis": [] })));
    assert_eq!(guilds.emoji(7), []);
}

#[test]
fn counts_what_is_new() {
    let mut guilds = guilds();
    let row = |channel: i64, guild: i64, count: u64, mentions: u64| json!({ "channel_id": channel, "guild_id": guild, "category_id": null, "count": count, "mentions": mentions });
    guilds.take(List::Unread, &json!([row(50, 5, 3, 2), row(60, 6, 2, 0)]));
    let read = |channel: i64, all: bool| {
        news("guild_channel_read", json!({ "guildId": 5, "channelId": channel, "allRead": all }))
    };
    assert_eq!(guilds.hear(&read(50, true)), []);
    assert_eq!(told(&guilds, NOW), [60]);
    assert_eq!(guilds.hear(&read(60, false)), [After::Ask(List::Unread)]);

    // Not their own, nor where they are; a mention comes after its message.
    guilds.open(Some(51), Some(54), false);
    for (channel, from) in [(51, 2), (54, 2), (52, ME), (53, 2), (53, 2)] {
        assert_eq!(guilds.hear(&message(5, channel, from)), []);
    }
    for channel in [51, 53, 55] {
        guilds.hear(&news("guild_mention", json!({ "guildId": 5, "channelId": channel })));
    }
    let count = |guilds: &Guilds| -> Vec<_> {
        guilds.unread().iter().map(|it| (it.channel, it.count, it.mentions)).collect()
    };
    assert_eq!(count(&guilds), [(60, 2, 0), (53, 2, 1), (55, 1, 1)]);
    // An answer from before it was opened.
    guilds.open(Some(60), None, false);
    guilds.take(List::Unread, &json!([row(60, 6, 2, 0)]));
    assert_eq!(count(&guilds), []);

    // Behind another window it's like any other.
    guilds.set_in_front(false);
    guilds.hear(&message(6, 60, 2));
    guilds.hear(&news("guild_mention", json!({ "guildId": 6, "channelId": 60 })));
    assert_eq!(count(&guilds), [(60, 1, 1)]);
    guilds.set_in_front(true);
    assert_eq!(count(&guilds), []);
}

#[test]
fn leaves_out_what_is_muted_but_not_mentions() {
    let mut guilds = guilds();
    let row = |channel: i64, guild: i64, category: Option<i64>, mentions: u64| json!({ "channel_id": channel, "guild_id": guild, "category_id": category, "count": 1, "mentions": mentions });
    guilds.take(
        List::Unread,
        &json!([
            row(50, 5, Some(9), 0),
            row(51, 5, Some(9), 1),
            row(52, 5, None, 0),
            row(60, 6, None, 0)
        ]),
    );
    guilds.take(List::GuildMutes, &json!([{ "guild_id": 5, "until": null }]));
    assert_eq!(told(&guilds, NOW), [51, 60]);
    assert!(!guilds.is_muted(Muted::Channel(50), NOW));
    let mute = |kind: &str, body: Value| news(kind, body);
    guilds.hear(&mute("guild_mute", json!({ "guildId": 6, "muted": true, "until": NOW + 60 })));
    assert_eq!(told(&guilds, NOW), [51]);
    assert_eq!((guilds.next_unmuted(NOW), guilds.next_unmuted(NOW + 60)), (Some(NOW + 60), None));
    // It's run out.
    assert_eq!(told(&guilds, NOW + 60), [51, 60]);
    guilds.hear(&mute("guild_mute", json!({ "guildId": 5, "muted": false, "until": null })));
    assert_eq!(told(&guilds, NOW), [50, 51, 52]);

    guilds.take(List::CategoryMutes, &json!([{ "category_id": 9, "guild_id": 5, "until": null }]));
    assert_eq!(told(&guilds, NOW), [51, 52,]);
    let is_muted = |guilds: &Guilds, channel| guilds.is_muted(Muted::Channel(channel), NOW);
    assert_eq!((guilds.mentions(5), guilds.mentions(6)), (1, 0));
    assert!(is_muted(&guilds, 50) && !guilds.has_own_mute(Muted::Channel(50), NOW));
    // Once it's opened a guild says where its channels are, and its threads are where those are.
    let channels =
        [channel(50, "text", Some(10), &json!({})), channel(53, "text", Some(9), &json!({}))];
    let thread = json!({ "id": 54, "parent_id": 53, "name": "t", "joined": true });
    guilds.put(&alpha(&channels, &[thread]));
    assert_eq!([50, 53, 54].map(|it| is_muted(&guilds, it)), [false, true, true]);
    let own = json!({ "guildId": 5, "channelId": 50, "muted": true, "until": null });
    guilds.hear(&mute("guild_channel_mute", own));
    assert!(guilds.has_own_mute(Muted::Channel(50), NOW));

    // One that isn't known, in a guild where a category's muted: it may be in that one.
    assert_eq!(guilds.hear(&message(5, 59, 2)), [After::AskSoon(List::Unread)]);
    assert_eq!(guilds.hear(&message(6, 69, 2)), []);
    assert_eq!(guilds.hear(&message(5, 53, 2)), []);

    guilds.take_level(&json!({ "guildId": 5, "channelId": 50, "level": "none" }));
    assert_eq!(guilds.level(50), Some(Level::None));
    // Nothing of it stays.
    assert_eq!(guilds.hear(&news("guild_remove", json!({ "guildId": 5 }))), [After::Gone(5)]);
    assert!(guilds.guild(5).is_none() && guilds.layout(5).is_none() && guilds.level(50).is_none());
    assert_eq!((guilds.mentions(5), guilds.next_unmuted(NOW)), (0, Some(NOW + 60)));
    assert!(!guilds.is_muted(Muted::Category(9), NOW) && guilds.talking(5).is_none());
    assert!(guilds.unread().iter().all(|it| it.guild == 6));
}

#[test]
fn follows_threads_and_what_is_watched() {
    let mut guilds = guilds();
    let thread = |id: i64, more: Value| {
        let mut thread = json!({ "id": id, "parent_id": 50, "name": "t", "archived": false });
        thread.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap());
        thread
    };
    let known = [thread(54, json!({ "joined": true })), thread(55, json!({ "joined": false }))];
    guilds.put(&alpha(&[channel(50, "text", None, &json!({}))], &known));
    let threads = |guilds: &Guilds| -> Vec<_> {
        let threads = &guilds.layout(5).unwrap().threads;
        threads.iter().map(|it| (it.id, it.joined)).collect()
    };
    guilds.hear(&message(5, 54, 2));
    guilds.hear(&message(5, 55, 2));
    assert_eq!(told(&guilds, NOW), [54]);

    // One that's changed comes first, and stays joined; one that's archived goes.
    let update =
        |thread: Value| news("guild_thread_update", json!({ "guildId": 5, "thread": thread }));
    guilds.hear(&update(thread(56, json!({}))));
    guilds.hear(&update(thread(54, json!({ "message_count": 3 }))));
    assert_eq!(threads(&guilds), [(54, true), (56, false), (55, false)]);
    let mine = guilds.layout(5).unwrap().thread(56).unwrap().my_permissions;
    assert_eq!(mine, Permissions::EVERYONE.in_thread());
    guilds.hear(&update(thread(56, json!({ "archived": true }))));
    guilds.hear(&update(thread(57, json!({ "parent_id": 404 }))));
    let member = |id: i64, joined: bool| {
        news("guild_thread_member", json!({ "guildId": 5, "threadId": id, "joined": joined }))
    };
    guilds.hear(&member(55, true));
    guilds.hear(&member(54, false));
    assert_eq!((threads(&guilds), told(&guilds, NOW)), (vec![(54, false), (55, true)], vec![]));
    guilds.hear(&message(5, 55, 2));
    guilds.hear(&news("guild_thread_delete", json!({ "guildId": 5, "threadId": 55 })));
    assert_eq!((threads(&guilds), told(&guilds, NOW)), (vec![(54, false)], vec![]));

    let current = json!({ "source": "youtube", "video_id": "x", "title": "A film" });
    let party = |party: Value| {
        news("guild_watch_party", json!({ "guildId": 5, "channelId": 50, "party": party }))
    };
    let watched = |guilds: &Guilds| {
        let party = guilds.layout(5).unwrap().channel(50).unwrap().watch_party.clone();
        party.map(|party| (party.title, party.playing))
    };
    guilds.hear(&party(json!({ "current": current, "playing": true })));
    assert_eq!(watched(&guilds), Some((Some("A film".to_owned()), true)));
    guilds.hear(&party(Value::Null));
    assert_eq!(watched(&guilds), None);
}

#[test]
fn has_a_rail_with_folders() {
    let mut guilds = guilds();
    assert_eq!(guilds.rail(), []);
    guilds.take(
        List::Folders,
        &json!([{ "id": 9, "name": "Both", "color": null, "guildIds": [5, 6] }]),
    );
    let both = guilds.rail();
    let [Item::Folder(folder)] = both.as_slice() else { panic!("{both:?}") };
    assert_eq!(
        (folder.guilds.as_slice(), guilds.folder_name(folder)),
        (&[5, 6][..], "Both".into())
    );
    let unnamed = Folder { name: None, ..folder.clone() };
    assert_eq!(guilds.folder_name(&unnamed), "Alpha, Beta");

    // Taken apart, the other way round.
    let apart = [Item::Guild(6), Item::Guild(5)];
    assert_eq!(guilds.set_rail(&apart), (vec![6, 5], vec![]));
    assert_eq!(guilds.rail(), apart);
    let folder = json!({ "id": 4, "name": null, "color": 1, "guildIds": [5, 6] });
    let order = json!({ "guildIds": [5, 6], "folders": [folder] });
    guilds.hear(&news("guild_order", order));
    assert_eq!(guilds.rail().iter().map(Item::key).collect::<Vec<_>>(), [rail::Key::Folder(4)]);
    // Folders that can't be asked for again stay.
    guilds.without_folders();
    assert_eq!(guilds.rail().len(), 1);
    let mut none = self::guilds();
    none.without_folders();
    assert_eq!(none.rail(), [Item::Guild(5), Item::Guild(6)]);
}

/// With the real server.
#[cfg(target_os = "linux")]
#[test]
fn a_server_tells_the_same() {
    use std::time::Duration;

    use tokio::time::timeout;

    use crate::server::{Live, Presence, Server, wait_for};
    use crate::throwaway::Throwaway;

    const PASSWORD: &str = "correct horse";
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    throwaway.register("ben", PASSWORD);
    let (ann, session) = throwaway.log_in("ann", PASSWORD).unwrap();
    let (ben, _) = throwaway.log_in("ben", PASSWORD).unwrap();
    let me = session.account.id;
    let post = |server: &Server, path: String, body: Value| -> Value {
        wait_for(server.post(path, &body).send()).unwrap()
    };
    let mut guilds = Guilds::new(me);
    assert!(!guilds.are_known());
    let ask_all = |guilds: &mut Guilds| {
        for list in List::ALL {
            guilds.take(list, &wait_for(list.ask(&ann)).unwrap());
        }
    };
    ask_all(&mut guilds);
    assert_eq!((guilds.all(), guilds.rail()), (&[][..], vec![]));

    let (_live, mut news) = Live::start(&ann, Presence::default());
    let mut hear = |guilds: &mut Guilds, until: &str| {
        wait_for(async {
            loop {
                let one = timeout(Duration::from_secs(10), news.recv()).await;
                let one = one.ok().flatten().unwrap_or_else(|| panic!("no {until}"));
                let after = guilds.hear(&one);
                if matches!(&one, News::Event { kind, .. } if kind == until) {
                    return after;
                }
            }
        })
    };
    hear(&mut guilds, "presence_snapshot");
    // Made on another device, and by ben, who asks ann in.
    let ours = wait_for(create_guild(&ann, "Test Guild")).unwrap()["id"].as_i64().unwrap();
    assert_eq!(hear(&mut guilds, "guild_add"), [After::Ask(List::Emoji)]);
    let theirs = post(&ben, "guilds".into(), json!({ "name": "Club" }))["id"].as_i64().unwrap();
    let invite = wait_for(create_invite(&ben, theirs, 3600, 5)).unwrap();
    assert!(invite.expires_at.is_some() && invite.max_uses == Some(5));
    assert_eq!(wait_for(ask_vanity(&ben, theirs)).unwrap(), Vanity { code: None, uses: 0 });
    let joined = wait_for(accept_invite(&ann, &invite.code)).unwrap();
    assert_eq!(joined["id"], theirs);
    let endless = wait_for(create_invite(&ben, theirs, 0, 0)).unwrap();
    assert_eq!((endless.expires_at, endless.max_uses), (None, None));
    hear(&mut guilds, "guild_add");
    assert_eq!(guilds.all().iter().map(|it| it.id).collect::<Vec<_>>(), [ours, theirs]);

    let layout = guilds.layout(ours).unwrap();
    let club = guilds.layout(theirs).unwrap();
    assert_eq!((layout.roles.len(), layout.channels.len(), layout.categories.len()), (1, 1, 1));
    assert!(layout.roles[0].is_everyone && layout.roles[0].name == "@everyone");
    assert!(layout.my_permissions.has(Permissions::MANAGE_GUILD));
    assert!(!club.my_permissions.has(Permissions::MANAGE_GUILD));
    let general = club.first(None).unwrap().id;
    let asked = wait_for(ask_guild(&ann, theirs)).unwrap();
    assert_eq!(Layout::read(&asked).as_ref(), Some(club));

    let say = |text: String| {
        let path = format!("channels/{general}/messages");
        post(&ben, path, json!({ "content": text }))["id"].as_i64().unwrap()
    };
    let hello = say(format!("hello <@{me}>"));
    hear(&mut guilds, "guild_mention");
    let expected = [Unread { channel: general, guild: theirs, count: 1, mentions: 1 }];
    assert_eq!(guilds.unread(), expected);
    ask_all(&mut guilds);
    assert_eq!(guilds.unread(), expected);
    let started = json!({ "name": "aside", "messageId": hello });
    let thread = post(&ben, format!("channels/{general}/threads"), started)["id"].as_i64().unwrap();
    while guilds.layout(theirs).unwrap().thread(thread).is_none() {
        hear(&mut guilds, "guild_thread_update");
    }

    let club = theirs;
    let category = guilds.layout(club).unwrap().categories[0].id;
    for what in [Muted::Channel(general), Muted::Category(category), Muted::Guild(club)] {
        let now = jiff::Timestamp::now().as_second();
        guilds.take_mute(&wait_for(set_mute(&ann, club, what, Some(Some(900)))).unwrap());
        assert!(guilds.has_own_mute(what, now) && guilds.muted_until(what).is_some());
        // As another device is told of it, and as it's asked for.
        ask_all(&mut guilds);
        assert!(guilds.has_own_mute(what, now));
        guilds.take_mute(&wait_for(set_mute(&ann, club, what, None)).unwrap());
        assert!(!guilds.is_muted(what, now));
    }
    guilds.take_mute(&wait_for(set_mute(&ann, club, Muted::Guild(club), Some(None))).unwrap());
    assert_eq!(guilds.muted_until(Muted::Guild(club)), None);
    assert!(guilds.has_own_mute(Muted::Guild(club), 0));
    guilds.take_mute(&wait_for(set_mute(&ann, club, Muted::Guild(club), None)).unwrap());
    assert!(!guilds.has_own_mute(Muted::Guild(club), 0));
    guilds.put(&wait_for(set_guild_level(&ann, club, Level::None)).unwrap());
    assert_eq!(guilds.layout(club).unwrap().my_level, Level::None);
    wait_for(mark_read(&ann, &[general, thread])).unwrap();
    ask_all(&mut guilds);
    assert_eq!(guilds.unread(), []);
    guilds.take_level(&wait_for(set_channel_level(&ann, general, Some(Level::All))).unwrap());
    ask_all(&mut guilds);
    assert_eq!(guilds.level(general), Some(Level::All));
    guilds.take_level(&wait_for(set_channel_level(&ann, general, None)).unwrap());
    assert_eq!(guilds.level(general), None);

    let folder = Folder { id: 9, name: None, color: Some(0xff), guilds: vec![theirs, ours] };
    let (order, folders) = guilds.set_rail(&[Item::Folder(folder.clone())]);
    wait_for(save_rail(&ann, &order, &folders)).unwrap();
    let mut other = Guilds::new(me);
    ask_all(&mut other);
    assert_eq!(other.rail(), [Item::Folder(folder.clone())]);
    assert_eq!(other.folder_name(&folder), "Club, Test Guild");

    let layout = guilds.layout(ours).unwrap();
    let (channel, category) = (layout.channels[0].id, layout.categories[0].id);
    wait_for(delete_category(&ann, ours, category)).unwrap();
    wait_for(delete_channel(&ann, ours, channel)).unwrap();
    while !guilds.layout(ours).unwrap().channels.is_empty() {
        hear(&mut guilds, "guild_update");
    }
    assert!(guilds.layout(ours).unwrap().categories.is_empty());

    wait_for(leave_guild(&ann, theirs)).unwrap();
    assert_eq!(hear(&mut guilds, "guild_remove"), [After::Gone(theirs)]);
    assert_eq!(guilds.rail(), [Item::Guild(ours)]);
}

#[test]
fn who_is_in_a_guild() {
    let mut guilds = guilds();
    let mut said = alpha(&[], &[]);
    let role = |id: i64, position: i64, color: Value| json!({ "id": id, "name": "", "position": position, "color": color });
    said["roles"] = json!([
        role(8, 3, Value::Null),
        role(7, 2, json!(0x00ff_0000)),
        role(4, 1, json!(0x0000_00ff))
    ]);
    guilds.put(&said);
    assert!(!guilds.has_members(5));
    // Nobody asked for them yet.
    guilds.hear(&news("guild_member_update", json!({ "guildId": 5, "userId": 2, "roleIds": [7] })));
    assert_eq!(guilds.shade(5, 2), None);

    guilds
        .take_members(5, &json!([{ "id": 1, "role_ids": [] }, { "id": 2, "role_ids": [4, 8, 7] }]));
    let shades = |guilds: &Guilds| [1, 2, 3].map(|who| guilds.shade(5, who));
    // The highest has no colour.
    assert_eq!(shades(&guilds), [None, Some(Colour::solid(0x00ff_0000)), None]);
    guilds.hear(&news("guild_member_update", json!({ "guildId": 5, "userId": 1, "roleIds": [4] })));
    guilds.hear(&news(
        "guild_member_add",
        json!({ "guildId": 5, "member": { "id": 3, "role_ids": [7] } }),
    ));
    guilds.hear(&news("guild_member_remove", json!({ "guildId": 5, "userId": 2 })));
    let blue = Some(Colour::solid(0x0000_00ff));
    assert_eq!(shades(&guilds), [blue, None, Some(Colour::solid(0x00ff_0000))]);

    let after = guilds.hear(&news("presence_snapshot", json!({})));
    assert_eq!(after.last(), Some(&After::AskMembers(5)));
    guilds.remove(5);
    assert!(!guilds.has_members(5));
}

/// Who and what a message in a channel can mention, and where channels are known from.
#[test]
fn knows_who_can_be_mentioned() {
    let mut guilds = guilds();
    let channels =
        [channel(61, "text", None, &json!({})), channel(62, "voice", Some(9), &json!({}))];
    let mut said = alpha(&channels, &[]);
    let role = |id: i64, mentionable: i64, is_everyone: i64| json!({ "id": id, "name": format!("r{id}"), "position": 1, "color": null, "mentionable": mentionable, "is_everyone": is_everyone });
    said["roles"] = json!([role(8, 1, 0), role(7, 0, 0), role(5, 0, 1)]);
    said["my_permissions"] = json!(0);
    guilds.put(&said);
    let roles = |guilds: &Guilds| {
        let who = guilds.mentionable(5);
        (who.roles.into_iter().map(|role| role.id).collect::<Vec<_>>(), who.everyone)
    };
    assert_eq!(roles(&guilds), (vec!["8".into()], false));
    said["my_permissions"] = json!(Permissions::MENTION_EVERYONE);
    guilds.put(&said);
    assert_eq!(roles(&guilds), (vec!["8".into(), "7".into()], true));
    let named = guilds.mentionable(5).channels.into_iter().map(|it| (it.id, it.category.is_some()));
    assert_eq!(named.collect::<Vec<_>>(), [("61".into(), false), ("62".into(), true)]);
    assert_eq!(guilds.channel(62).map(|(guild, it)| (guild, it.id)), Some((5, 62)));
    assert!(guilds.channel(99).is_none());

    guilds.take_members(5, &json!([{ "id": 3 }, { "id": 1 }, { "id": 2 }]));
    assert_eq!(guilds.people(5, 61), [1, 2, 3]);
    // Only of the one that's open.
    guilds.take_viewers(5, 61, &json!([1, 2]));
    assert_eq!(guilds.people(5, 61), [1, 2, 3]);
    guilds.open(Some(61), None, false);
    guilds.take_viewers(5, 61, &json!([1, 2]));
    assert_eq!((guilds.people(5, 61), guilds.people(5, 62)), (vec![1, 2], vec![1, 2, 3]));
    let joins =
        |guild: i64| news("guild_member_add", json!({ "guildId": guild, "member": { "id": 4 } }));
    assert_eq!(guilds.hear(&joins(5)), [After::AskViewers(5, 61)]);
    assert_eq!(guilds.hear(&joins(6)), []);
    guilds.open(Some(62), None, false);
    assert_eq!(guilds.hear(&joins(5)), []);
}

#[test]
fn finds_the_emoji_of_guilds() {
    let mut guilds = guilds();
    let one =
        |id: i64, guild: i64, name: &str| json!({ "id": id, "guild_id": guild, "name": name });
    let first = guilds.all()[0].id;
    let last = guilds.all().last().unwrap().id;
    assert_ne!(first, last);
    let all = json!([
        one(1, last, "Blob"),
        one(2, last, "party_blob"),
        one(3, first, "blobby"),
        one(4, first, "Blob")
    ]);
    guilds.take(List::Emoji, &all);
    let found = |wanted, most| {
        guilds.find_emoji(wanted, most).into_iter().map(|it| it.id).collect::<Vec<_>>()
    };
    assert_eq!(found("blob", 9), ["4", "1", "3", "2"]);
    assert_eq!(found(":BLOB:", 2), ["4", "1"]);
    assert_eq!(found("party blob", 9), ["2"]);
    assert_eq!(found(" ", 9), [""; 0]);
    assert_eq!(guilds.emoji_named("Blob").unwrap().id, "4");
    assert!(guilds.emoji_named("blob").is_none());
    assert_eq!(guilds.emoji_by_id("2").unwrap().name, "party_blob");
    assert_eq!(
        guilds.with_emoji().map(|(guild, all)| (guild.id, all.len())).collect::<Vec<_>>(),
        [(first, 2), (last, 2)]
    );
}

/// Who's listed beside a channel, under what, and what may be done with them.
#[test]
fn lists_who_is_in_a_guild() {
    use crate::directory::{self, Directory, Kept};

    let mut guilds = guilds();
    let role = |id: i64, position: i64, hoist: bool| json!({ "id": id, "name": format!("r{id}"), "position": position, "color": null, "hoist": hoist, "is_everyone": 0 });
    let mut said = alpha(&[channel(61, "text", None, &json!({}))], &[]);
    said["roles"] = json!([role(9, 3, false), role(8, 2, true), role(7, 1, true)]);
    said["my_permissions"] = json!(Permissions::of(&[Permissions::KICK_MEMBERS]));
    said["levels"] = json!({ "enabled": true, "xpPerLevel": 100, "levelShort": "st", "showInMemberList": true, "sources": {} });
    guilds.put(&said);
    let member = |id: i64, roles: &[i64], xp: u64| json!({ "id": id, "role_ids": roles, "xp": xp });
    let all = [
        member(1, &[9], 0),
        member(2, &[7, 8], 250),
        member(3, &[7], 99),
        member(4, &[], 100),
        member(5, &[8], 0),
        member(6, &[], 0),
    ];
    guilds.take_members(5, &json!(all));

    let mut directory = Directory::new(ME);
    let names = [(1, "me"), (2, "Zoe"), (3, "Émile"), (4, "bob"), (5, "gone"), (6, "Ann")];
    let people =
        names.map(|(id, name)| json!({ "id": id, "username": name, "display_name": null }));
    directory.take(directory::List::People, &json!(people), Kept(false));
    let online = [1, 2, 3, 4, 6].map(|id| (id.to_string(), json!("online")));
    let online: serde_json::Map<_, _> = online.into_iter().collect();
    directory.hear(&news("presence_snapshot", json!({ "statuses": online })));
    let listed = |guilds: &Guilds| {
        let all = guilds.listed(5, 61, &directory).into_iter();
        all.map(|it| (it.why, it.people)).collect::<Vec<_>>()
    };
    assert_eq!(
        listed(&guilds),
        [
            (Together::Role("r8".into()), vec![2]),
            (Together::Role("r7".into()), vec![3]),
            (Together::Online, vec![6, 4, 1]),
            (Together::Offline, vec![5]),
        ]
    );

    assert_eq!([1, 2, 3, 4].map(|who| guilds.shown_level(5, who)), [None, Some(2), None, Some(1)]);
    guilds.hear(&news("guild_member_xp", json!({ "guildId": 5, "userId": 3, "xp": 1200 })));
    assert_eq!(guilds.shown_level(5, 3), Some(12));
    assert_eq!(guilds.roles_of(5, 2).map(|role| role.id).collect::<Vec<_>>(), [8, 7]);

    // It's ours, so everything that's allowed may be done with anybody but us.
    assert_eq!(guilds.deeds(5, 2, false), [Deed::MakeOwner, Deed::Kick]);
    assert_eq!(guilds.deeds(5, 2, true), [Deed::Kick]);
    assert_eq!((guilds.deeds(5, ME, false), guilds.deeds(5, 77, false)), (vec![], vec![]));
    // Somebody else's: only with those below.
    said["owner"] = json!(4);
    guilds.put(&said);
    assert_eq!([2, 3, 4].map(|who| guilds.deeds(5, who, false).len()), [1, 1, 0]);
    guilds.hear(&news("guild_member_update", json!({ "guildId": 5, "userId": 3, "roleIds": [9] })));
    assert_eq!(guilds.deeds(5, 3, false), []);
}

#[test]
fn a_card_has_somebodys_roles() {
    let mut guilds = guilds();
    let role = |id: i64, position: i64, bot: Option<i64>| json!({ "id": id, "name": format!("r{id}"), "position": position, "color": null, "bot_id": bot, "is_everyone": u8::from(id == 6) });
    let mut said = alpha(&[channel(61, "text", None, &json!({}))], &[]);
    said["roles"] =
        json!([role(9, 4, None), role(8, 3, Some(77)), role(7, 2, None), role(6, 0, None)]);
    said["my_permissions"] =
        json!(Permissions::of(&[Permissions::MANAGE_ROLES, Permissions::MANAGE_LEVELS]));
    guilds.put(&said);
    let member = |id: i64, roles: &[i64]| json!({ "id": id, "role_ids": roles, "joined_at": 5 });
    guilds.take_members(5, &json!([member(ME, &[9]), member(2, &[7, 8]), member(3, &[9])]));
    let card = |guilds: &Guilds, who: i64| {
        let Roles { has, may_change, to_give } = guilds.roles_on_card(5, who);
        let has: Vec<_> = has.into_iter().map(|(role, is_ours)| (role.id, is_ours)).collect();
        (has, may_change, to_give.into_iter().map(|role| role.id).collect::<Vec<_>>())
    };
    // It's ours. A bot's own role is neither given nor taken.
    assert_eq!(card(&guilds, 2), (vec![(8, false), (7, true)], true, vec![9]));
    assert!(guilds.may_change_levels(5));
    assert_eq!(guilds.member(5, 2).and_then(|it| it.joined_at), Some(5));

    // Somebody else's: only roles below ours, for those below us and ourselves.
    said["owner"] = json!(4);
    guilds.put(&said);
    assert_eq!(card(&guilds, 2), (vec![(8, false), (7, true)], true, vec![]));
    assert_eq!(card(&guilds, 3), (vec![(9, false)], false, vec![]));
    assert_eq!(card(&guilds, ME), (vec![(9, false)], true, vec![7]));
    said["my_permissions"] = json!(Permissions::of(&[Permissions::KICK_MEMBERS]));
    guilds.put(&said);
    assert_eq!(card(&guilds, 2), (vec![(8, false), (7, false)], false, vec![]));
    assert!(!guilds.may_change_levels(5));
}

#[test]
fn levels_go_on() {
    let levels = |each: u64| Levels { xp_per_level: each, ..Levels::default() };
    assert_eq!((levels(100).level_of(250), levels(100).into_level(250)), (2, 50));
    assert!(levels(100).shows_xp() && !levels(1).shows_xp());
    assert_eq!(
        (levels(1).level_of(7), levels(1).into_level(7), levels(0).into_level(7)),
        (7, 0, 0)
    );
}

#[test]
fn long_numbers_are_short() {
    let all = [0, 999, 1000, 1250, 9999, 12_900, 100_000, 1_000_000, 2_540_000_000];
    let short = ["0", "999", "1k", "1.2k", "9.9k", "12k", "100k", "1m", "2.5b"];
    assert_eq!(all.map(compact), short);
}

#[test]
#[cfg(target_os = "linux")]
fn channels_are_made_and_changed_on_the_server() {
    use crate::server::wait_for;
    use crate::throwaway::Throwaway;

    const PASSWORD: &str = "correct horse";
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let (ann, _) = throwaway.log_in("ann", PASSWORD).unwrap();
    let guild = wait_for(create_guild(&ann, "Club")).unwrap()["id"].as_i64().unwrap();
    let layout = || Layout::read(&wait_for(ask_guild(&ann, guild)).unwrap()).unwrap();
    let voice = VoiceSettings { bitrate: 96_000, user_limit: 5, region: None };
    let mut draft = Draft {
        name: "Film Club".into(),
        kind: ChannelType::Voice,
        topic: String::new(),
        category: None,
        nsfw: false,
        voice,
    };
    let lounge = wait_for(create_channel(&ann, guild, &draft, None)).unwrap();
    let made = layout().channel(lounge).unwrap().clone();
    assert_eq!((made.name.as_str(), VoiceSettings::of(&made)), ("film-club", voice));
    (draft.kind, draft.topic) = (ChannelType::Text, "Films".into());
    let hidden = wait_for(create_channel(&ann, guild, &draft, Some(&[]))).unwrap();
    let before = layout().channel(hidden).unwrap().clone();
    assert!(before.private && before.topic.as_deref() == Some("Films"));

    wait_for(create_category(&ann, guild, "Evenings", Some(&[]))).unwrap();
    let evenings = layout().categories.iter().find(|it| it.name == "Evenings").unwrap().clone();
    assert!(evenings.private);
    wait_for(rename_category(&ann, guild, evenings.id, "Nights")).unwrap();
    (draft.name, draft.topic) = ("Books".into(), String::new());
    (draft.category, draft.nsfw) = (Some(evenings.id), true);
    wait_for(change_channel(&ann, guild, &before, &draft)).unwrap();
    let copy = wait_for(copy_channel(&ann, guild, hidden, "More Books")).unwrap();
    let layout = layout();
    assert!(layout.categories.iter().any(|it| it.name == "Nights"));
    for (id, name) in [(hidden, "books"), (copy, "more-books")] {
        let it = layout.channel(id).unwrap();
        assert_eq!((it.name.as_str(), &it.topic, it.nsfw), (name, &None, true));
        assert_eq!(it.category_id, Some(evenings.id));
    }
    assert_eq!(wait_for(ask_regions(&ann)).unwrap().len(), 1);
}

#[test]
#[cfg(target_os = "linux")]
fn who_may_do_what_is_changed_on_the_server() {
    use crate::permissions::{Override, Says, Target};
    use crate::server::wait_for;
    use crate::throwaway::Throwaway;

    const PASSWORD: &str = "correct horse";
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let (ann, session) = throwaway.log_in("ann", PASSWORD).unwrap();
    let guild = wait_for(create_guild(&ann, "Club")).unwrap()["id"].as_i64().unwrap();
    let layout = Layout::read(&wait_for(ask_guild(&ann, guild)).unwrap()).unwrap();
    let everyone = Target::Role(layout.roles.iter().find(|it| it.is_everyone).unwrap().id);
    let (category, channel) = (layout.categories[0].id, layout.channels[0].id);
    assert_eq!(layout.channels[0].category_id, Some(category));
    let (category, channel_too) = (Whose::Category(category), Whose::Channel(channel));
    let ask = |whose| wait_for(ask_overrides(&ann, guild, whose)).unwrap();
    let set = |whose, one: &Override| wait_for(set_override(&ann, guild, whose, one)).unwrap();

    // The channel follows its category until it has its own.
    let quiet = Override::none(everyone).saying(Permissions::SEND_MESSAGES, Says::Deny);
    assert!(set(category, &quiet) >= 1);
    assert_eq!(ask(channel_too).of(everyone), quiet);
    let own = Override::none(Target::Member(session.account.id));
    let own = own.saying(Permissions::SEND_MESSAGES, Says::Allow);
    assert_eq!(set(channel_too, &own), 0);
    assert_eq!(ask(channel_too).of(own.target), own);
    assert!(!ask(channel_too).are_as(&ask(category)));
    wait_for(sync_channel(&ann, guild, channel)).unwrap();
    assert!(ask(channel_too).are_as(&ask(category)));
    set(category, &Override::none(everyone));
    assert!(ask(category).are_as(&Overrides::default()));
}

#[test]
#[cfg(target_os = "linux")]
fn webhooks_are_made_and_changed_on_the_server() {
    use crate::server::wait_for;
    use crate::throwaway::Throwaway;

    const PASSWORD: &str = "correct horse";
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let (ann, _) = throwaway.log_in("ann", PASSWORD).unwrap();
    let guild = wait_for(create_guild(&ann, "Club")).unwrap()["id"].as_i64().unwrap();
    let layout = Layout::read(&wait_for(ask_guild(&ann, guild)).unwrap()).unwrap();
    let channel = &layout.channels[0];
    assert!(channel.may_change_webhooks());
    let made = wait_for(create_webhook(&ann, channel.id, "Films")).unwrap();
    assert!(made.user.is_some_and(|maker| maker.username == "ann") && !made.token.is_empty());
    let link = ann.place().webhook_link(&made.id, &made.token);
    assert!(link.starts_with(ann.place().api().as_str().trim_end_matches('/')));
    assert!(link.ends_with(&format!("/webhooks/{}/{}", made.id, made.token)));
    let change = WebhookChange { name: Some("Books".into()), picture: Some(None) };
    let changed = wait_for(change_webhook(&ann, &made.id, &change)).unwrap();
    assert!(changed.name == "Books" && changed.avatar_url.is_none());
    let all = || wait_for(ask_webhooks(&ann, channel.id)).unwrap();
    assert!(all().iter().map(|it| it.name.as_str()).eq(["Books"]));
    wait_for(delete_webhook(&ann, &made.id)).unwrap();
    assert!(all().is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn settings_are_kept_by_the_real_server() {
    use crate::permissions::Role;
    use crate::server::wait_for;
    use crate::throwaway::Throwaway;

    const PASSWORD: &str = "correct horse";
    let throwaway = Throwaway::start();
    for username in ["ann", "ben"] {
        let user =
            json!({ "username": username, "password": PASSWORD, "terms": throwaway.terms() });
        throwaway.today("register", user);
    }
    let (ann, _) = throwaway.log_in("ann", PASSWORD).unwrap();
    let (ben, his) = throwaway.log_in("ben", PASSWORD).unwrap();
    let guild = wait_for(create_guild(&ann, "Club")).unwrap()["id"].as_i64().unwrap();
    let now = || wait_for(ask_guild(&ann, guild)).unwrap();
    let change = |to: GuildChange| wait_for(change_guild(&ann, guild, &to)).unwrap();

    let general = Layout::read(&now()).unwrap().channels[0].id;
    change(GuildChange::Name("Film Club".into()));
    change(GuildChange::JoinsIn(Some(general)));
    change(GuildChange::SaysWhoLeft(true));
    let said = now();
    assert_eq!(said["name"], "Film Club");
    let log = JoinLog { channel_id: Some(general), leaves: true };
    assert_eq!(Layout::read(&said).unwrap().join_log, log);
    change(GuildChange::JoinsIn(None));
    assert_eq!(Layout::read(&now()).unwrap().join_log, JoinLog { channel_id: None, leaves: true });
    change(GuildChange::NoIcon);

    let roles = || Layout::read(&now()).unwrap().roles;
    let make = |name: &str| wait_for(create_role(&ann, guild, name)).unwrap();
    let (mods, cooks) = (make("Mods"), make("Cooks"));
    let order = |all: &[Role]| all.iter().map(|role| role.id).collect::<Vec<_>>();
    let everyone = roles()[2].clone();
    assert_eq!(order(&roles()), [mods, cooks, everyone.id]);
    wait_for(order_roles(&ann, guild, &[cooks, mods])).unwrap();
    assert_eq!(order(&roles()), [cooks, mods, everyone.id]);
    let draft = RoleDraft {
        name: "Chefs".into(),
        color: Some(0xe6_7e22),
        hoist: true,
        mentionable: true,
        permissions: Permissions::KICK_MEMBERS,
    };
    wait_for(change_role(&ann, guild, &roles()[0], &draft)).unwrap();
    assert_eq!(RoleDraft::of(&roles()[0]), draft);
    let less = RoleDraft { permissions: Permissions::VIEW_CHANNEL, ..RoleDraft::of(&everyone) };
    wait_for(change_role(&ann, guild, &everyone, &less)).unwrap();
    assert_eq!(roles()[2].permissions, Permissions::VIEW_CHANNEL);
    wait_for(delete_role(&ann, guild, mods)).unwrap();
    assert_eq!(order(&roles()), [cooks, everyone.id]);

    let vanity = wait_for(set_vanity(&ann, guild, Some("film-club"))).unwrap();
    assert_eq!(vanity, Vanity { code: Some("film-club".into()), uses: 0 });
    wait_for(accept_invite(&ben, "film-club")).unwrap();
    assert_eq!(wait_for(ask_vanity(&ann, guild)).unwrap().uses, 1);
    assert!(wait_for(set_vanity(&ben, guild, None)).is_err());
    assert_eq!(wait_for(set_vanity(&ann, guild, None)).unwrap().code, None);

    let made = wait_for(create_invite(&ann, guild, 3600, 5)).unwrap();
    let all = wait_for(ask_invites(&ann, guild)).unwrap();
    let invite = ActiveInvite {
        code: made.code.clone(),
        creator_username: "ann".into(),
        expires_at: made.expires_at,
        max_uses: Some(5),
        uses: 0,
    };
    assert_eq!(all, [invite]);
    wait_for(revoke_invite(&ann, &made.code)).unwrap();
    assert_eq!(wait_for(ask_invites(&ann, guild)).unwrap(), []);

    let him = his.account.id;
    wait_for(do_deed(&ann, guild, him, Deed::Ban)).unwrap();
    let bans = wait_for(ask_bans(&ann, guild)).unwrap();
    assert_eq!(bans, [Banned { id: him, username: "ben".into() }]);
    wait_for(unban(&ann, guild, him)).unwrap();
    assert_eq!(wait_for(ask_bans(&ann, guild)).unwrap(), []);

    wait_for(delete_guild(&ann, guild)).unwrap();
    assert!(wait_for(ask_guild(&ann, guild)).is_err());
}
