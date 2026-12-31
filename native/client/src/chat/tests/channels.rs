//! Channels of guilds, which the server reads along with.

use super::super::reader::Reader;
use super::*;
use crate::guilds::{
    archive_thread, ask_threads, create_thread, delete_thread, follow_thread, rename_thread,
};

const LINK: &str = "https://a.test/page";

/// As the server has one that's sent at this time.
fn message(id: i64, at: i64) -> Message {
    let row = json!({ "id": id, "sender_id": 5, "timestamp": at, "content": id.to_string(), "sender_username": "ben" });
    Reader::Plain.message(read(&row).unwrap())
}

fn ids(timeline: &Timeline) -> Vec<i64> {
    timeline.messages().iter().filter_map(|message| message.id.stored()).collect()
}

/// What's brought in from elsewhere is older than its number says.
#[test]
fn a_channel_is_in_order_of_time() {
    let mut timeline = Timeline::by_time();
    timeline.older(vec![message(90, 10), message(91, 10), message(2, 50)], true);
    timeline.apply(Change::New(Box::new(message(92, 20))));
    timeline.apply(Change::New(Box::new(message(3, 60))));
    assert_eq!(ids(&timeline), [90, 91, 92, 2, 3]);
    assert_eq!((timeline.oldest(), timeline.latest()), (Some(90), Some(3)));
    assert_eq!(timeline.highest(), Some(92));

    // The newest page again: one of them's gone since, and one's new.
    let added = timeline.newest(vec![message(92, 20), message(3, 60), message(4, 60)], false);
    assert_eq!(added.iter().filter_map(|one| one.id.stored()).collect::<Vec<_>>(), [4]);
    assert_eq!(ids(&timeline), [90, 91, 92, 3, 4]);
    // What's here now and nothing older.
    timeline.replace(vec![message(3, 60), message(4, 60)], true);
    assert_eq!(ids(&timeline), [3, 4]);
    // A full page that doesn't reach back.
    timeline.newest(vec![message(1, 70), message(5, 80)], true);
    assert_eq!((ids(&timeline), timeline.has_more), (vec![1, 5], true));

    // Brought to one from long ago, nothing new is added until the newest are there.
    let page = Page { messages: vec![message(90, 10), message(91, 10)], has_more: false };
    timeline.around(page, true);
    assert!(!timeline.apply(Change::New(Box::new(message(6, 90)))));
    assert!(timeline.newest(vec![message(6, 90)], false).is_empty());
    assert_eq!((ids(&timeline), timeline.has_newer()), (vec![90, 91], true));
    timeline.newer(vec![message(91, 10), message(92, 20), message(6, 90)], false);
    assert_eq!((ids(&timeline), timeline.has_newer()), (vec![90, 91, 92, 6], false));
}

/// A bot's to them alone is among the others, but isn't one of them.
#[test]
fn what_a_bot_says_to_one_person() {
    let private = |id: i64, at| Box::new(message((1 << 52) + id, at));
    let mut timeline = Timeline::by_time();
    timeline.older(vec![message(1, 10), message(2, 20), message(3, 30)], false);
    let ids = |timeline: &Timeline| -> Vec<i64> {
        let all = with_private(timeline.messages(), timeline.private());
        all.iter().filter_map(|one| Some(one.id.number()? % (1 << 52))).collect()
    };
    assert!(
        timeline.apply(Change::New(private(7, 20))) && timeline.apply(Change::New(private(8, 40)))
    );
    assert!(!timeline.apply(Change::New(private(8, 40))));
    assert_eq!(ids(&timeline), [1, 2, 7, 3, 8]);
    assert_eq!((timeline.latest(), timeline.highest()), (Some(3), Some(3)));
    // They stay when the newest are asked for again, but not where nothing newer is shown.
    timeline.replace(vec![message(3, 30), message(4, 50)], true);
    assert_eq!(ids(&timeline), [7, 3, 8, 4]);
    timeline.around(Page { messages: vec![message(1, 10), message(2, 20)], has_more: false }, true);
    assert_eq!(ids(&timeline), [1, 2, 7]);
    let other = Message { is_edited: true, ..*private(7, 20) };
    assert!(timeline.apply(Change::Replaced(Box::new(other))) && timeline.private()[0].is_edited);
    assert!(timeline.apply(Change::Deleted((1 << 52) + 7)));
    assert!(!timeline.apply(Change::Deleted((1 << 52) + 7)));
    assert_eq!(ids(&timeline), [1, 2]);
}

/// Applies something the server could say. Whether that changed anything.
fn tell(chat: &Chat, timeline: &mut Timeline, kind: &str, body: &Value) -> bool {
    let Some(heard) = chat.hear(kind, body, timeline) else { return false };
    let change = wait_for(chat.open(heard)).unwrap();
    change.is_some_and(|change| timeline.apply(change))
}

#[test]
fn a_guilds_channel() {
    let throwaway = Throwaway::start();
    for name in ["ann", "ben"] {
        throwaway.register(name, PASSWORD);
    }
    let (ann, ben) = (Native::new(&throwaway, "ann"), Native::new(&throwaway, "ben"));
    let (me, them) = (ann.session.account.id, ben.session.account.id);
    let post = |who: &Native, path: &str, body: Value| -> Value {
        wait_for(who.server.post(path, &body).send()).unwrap()
    };
    let guild = post(&ann, "guilds", json!({ "name": "Games" }));
    let general = guild["channels"][0]["id"].as_i64().unwrap();
    let invite = post(&ann, &format!("guilds/{}/invites", guild["id"]), json!({}));
    post(&ben, &format!("invites/{}", invite["code"].as_str().unwrap()), json!({}));

    let (chat, theirs) = (ann.chats.channel(general), ben.chats.channel(general));
    assert_eq!((chat.id(), chat.follow().is_none()), (format!("channel-{general}"), true));
    let (_live, mut news) = ann.live();
    let mut timeline = chat.timeline();

    // They call us, and answer themselves.
    let first = wait_for(theirs.send("a-nonce-of-bens-1", &format!("hi <@{me}>"), None)).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_message_new");
    let first_id = first.id.stored().unwrap();
    wait_for(theirs.send("a-nonce-of-bens-2", LINK, Some(first_id))).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_message_new");
    let shown = timeline.messages()[1].clone();
    let parent = shown.parent.as_ref().unwrap();
    assert_eq!((parent.id, parent.by, &*shown.by_name), (first_id, Some(them), "ben"));
    assert_eq!(parent.body, Some(first.body.clone()));
    assert_eq!(wait_for(chat.mark_read(timeline.highest().unwrap())).unwrap(), Some(first_id));

    // Ours is shown at once, stored once however often it's sent, and changed.
    let text = "**mine** @everyone";
    timeline.sending(chat.draft("a-nonce-of-anns-1", text, None));
    let mine = wait_for(chat.send("a-nonce-of-anns-1", text, None)).unwrap();
    let again = wait_for(chat.send("a-nonce-of-anns-1", text, None)).unwrap();
    assert_eq!(mine.id, again.id);
    timeline.sent("a-nonce-of-anns-1", mine.clone());
    hear(&chat, &mut news, &mut timeline, "guild_message_new");
    assert_eq!(timeline.messages().len(), 3);
    assert!(timeline.messages()[2].plain.as_ref().unwrap().calls.everyone);
    timeline.apply(wait_for(chat.edit(&mine, "changed")).unwrap());
    hear(&chat, &mut news, &mut timeline, "guild_message_edit");
    let changed = timeline.messages()[2].clone();
    assert_eq!((&changed.body, changed.is_edited), (&Body::Text("changed".into()), true));
    assert_eq!(changed.nonce.as_deref(), Some("a-nonce-of-anns-1"));
    assert!(!changed.plain.as_ref().unwrap().calls.everyone);
    let said = wait_for(chat.versions(&changed)).unwrap();
    assert_eq!(said[0].body, Body::Text(text.into()));

    // Reactions are the emoji themselves.
    let reacted = react(&chat, &shown, "👍");
    timeline.apply(reacted);
    wait_for(theirs.react(&shown, "🎉")).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_reaction_add");
    hear(&chat, &mut news, &mut timeline, "guild_reaction_add");
    let given = |timeline: &Timeline| -> Vec<(i64, String)> {
        let all = timeline.messages()[1].reactions.iter();
        all.map(|one| (one.by, one.emoji.to_string())).collect()
    };
    assert_eq!(given(&timeline), [(me, "👍".to_owned()), (them, "🎉".to_owned())]);
    let id = shown.id.stored().unwrap();
    let ours = timeline.messages()[1].reactions[0].id;
    timeline.apply(wait_for(chat.unreact(id, ours)).unwrap());
    assert_eq!(given(&timeline), [(them, "🎉".to_owned())]);

    // Pinned, which is told of between the messages.
    timeline.apply(wait_for(chat.set_pinned(id, true)).unwrap());
    hear(&chat, &mut news, &mut timeline, "guild_message_new");
    assert_eq!(timeline.messages()[3].body, Body::Pinned);
    let pins = wait_for(chat.pins()).unwrap();
    assert_eq!((pins.len(), &pins[0].id), (1, &shown.id));
    timeline.apply(wait_for(chat.set_pinned(id, false)).unwrap());
    assert!(timeline.messages()[1].pin.is_none());

    // The server's own previews of links, which who sent it or a moderator takes away.
    let embeds = json!([{ "type": "link", "url": LINK, "title": "A page", "color": 255 }]);
    let of = json!({ "channelId": general, "messageId": id, "link_embeds": embeds });
    assert!(tell(&chat, &mut timeline, "guild_message_embeds", &of));
    let place = ann.server.place();
    let previews = |timeline: &Timeline| timeline.messages()[1].previews(place).len();
    assert_eq!(previews(&timeline), 1);
    timeline.apply(wait_for(chat.hide_previews(id, true)).unwrap());
    assert_eq!(previews(&timeline), 0);
    timeline.apply(wait_for(chat.hide_previews(id, false)).unwrap());
    assert_eq!(previews(&timeline), 1);

    // A GIF site's page is its GIF, in the place of its address if there's nothing else in the message.
    let gif = json!({ "type": "gifv", "url": LINK, "provider": { "name": "Tenor" }, "thumbnail": { "url": "https://a.test/a.gif", "width": 4, "height": 3 } });
    let of = json!({ "channelId": general, "messageId": id, "link_embeds": [gif] });
    assert!(tell(&chat, &mut timeline, "guild_message_embeds", &of));
    let mut said = (*timeline.messages()[1]).clone();
    assert!(matches!(&said.previews(place)[..], [Preview::Gif { file, site: Some(site) }]
        if file.width == Some(4) && site == "Tenor"));
    said.body = Body::Text(format!("See {LINK}").into());
    assert!(!said.is_only_gif() && said.has_previews(place));
    said.body = Body::Text(format!(" {LINK}\n").into());
    assert!(said.is_only_gif());
    timeline.apply(wait_for(chat.hide_previews(id, true)).unwrap());
    said.plain = timeline.messages()[1].plain.clone();
    assert!(!said.is_only_gif() && !said.has_previews(place));

    // A webhook has a name and a picture of its own, also where it's answered.
    let path = format!("channels/{general}/webhooks");
    let webhook = post(&ann, &path, json!({ "name": "Weather" }));
    let path = format!("webhooks/{}/{}", webhook["id"], webhook["token"].as_str().unwrap());
    let body = json!({ "content": "Rain", "embeds": [{ "title": "Today" }] });
    wait_for(ann.server.post(path.replace('"', ""), &body).done()).unwrap();
    while timeline.messages().last().unwrap().body != Body::Text("Rain".into()) {
        hear(&chat, &mut news, &mut timeline, "guild_message_new");
    }
    let rain = timeline.messages().last().unwrap().clone();
    let plain = rain.plain.as_ref().unwrap();
    assert_eq!((rain.by, &*rain.by_name, plain.panels.len()), (0, "Weather", 1));
    assert!(plain.webhook.is_some());
    let answer = wait_for(chat.send("a-nonce-of-anns-2", "Oh no", rain.id.stored())).unwrap();
    let parent = answer.parent.unwrap();
    assert_eq!((&parent.webhook, parent.body.as_ref()), (&plain.webhook, Some(&rain.body)));

    // Nothing of another channel's.
    let other = json!({ "channelId": general + 1, "messageId": id });
    assert!(!tell(&chat, &mut timeline, "guild_message_delete", &other));
    let history = json!({ "channelId": general });
    assert!(chat.is_other("guild_history_changed", &history));
    assert!(!ann.chats.channel(general + 1).is_other("guild_history_changed", &history));
    assert!(!wait_for(chat.tell_typing()));

    timeline.apply(wait_for(chat.delete(id)).unwrap());
    assert!(timeline.find(id).is_none());
    wait_for(theirs.delete(first_id)).unwrap();
    while timeline.find(first_id).is_some() {
        hear(&chat, &mut news, &mut timeline, "guild_message_delete");
    }
    assert!(wait_for(theirs.delete(mine.id.stored().unwrap())).is_err());
}

/// Until it's over, only how many voted.
#[test]
fn a_poll_that_hides_who_chose_what() {
    let throwaway = Throwaway::start();
    for name in ["ann", "ben"] {
        throwaway.register(name, PASSWORD);
    }
    let (ann, ben) = (Native::new(&throwaway, "ann"), Native::new(&throwaway, "ben"));
    let guild = wait_for(ann.server.post("guilds", &json!({ "name": "Games" })).send::<Value>());
    let guild = guild.unwrap();
    let general = guild["channels"][0]["id"].as_i64().unwrap();
    let path = format!("guilds/{}/invites", guild["id"]);
    let invite = wait_for(ann.server.post(path, &json!({})).send::<Value>()).unwrap();
    let path = format!("invites/{}", invite["code"].as_str().unwrap());
    wait_for(ben.server.post(path, &json!({})).done()).unwrap();
    let (chat, theirs) = (ann.chats.channel(general), ben.chats.channel(general));
    let (_live, mut news) = ann.live();
    let mut timeline = chat.timeline();

    let choice =
        |id: &str| Choice { id: id.to_owned(), text: id.to_owned(), emoji: None, added: None };
    let poll = Poll {
        question: "Which?".to_owned(),
        is_multiple: false,
        round: Some("round123".to_owned()),
        is_hidden: true,
        lasts: Some(3600),
        ended_at: None,
        options: vec![choice("aaaaaaa1"), choice("aaaaaaa2")],
    };
    let sent = wait_for(chat.send("a-nonce-for-a-poll", &poll.text(), None)).unwrap();
    let id = sent.id.stored().unwrap();
    wait_for(chat.time_poll(id, 3600)).unwrap();
    timeline.sent("a-nonce-for-a-poll", sent.clone());
    let added = json!({ "i": "bbbbbbb1", "r": "round123", "t": "Neither" });
    wait_for(theirs.react(&sent, &format!("poll:+{added}"))).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_reaction_add");
    assert_eq!(timeline.messages()[0].reactions.len(), 1);
    // Whoever made the poll takes it out.
    for gone in wait_for(chat.remove_answer(id, "bbbbbbb1")).unwrap() {
        timeline.apply(gone);
    }
    assert!(timeline.messages()[0].reactions.is_empty());

    wait_for(theirs.react(&sent, "poll:aaaaaaa1")).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_poll_voters");
    let known = |timeline: &Timeline| {
        let poll = &timeline.messages()[0];
        (poll.reactions.len(), poll.plain.as_ref().unwrap().hidden_voters)
    };
    assert_eq!(known(&timeline), (0, Some(1)));
    timeline.apply(wait_for(chat.votes(id)).unwrap());
    assert_eq!(known(&timeline), (0, Some(1)));

    let ended = poll.ended(now()).text();
    timeline.apply(wait_for(chat.edit(&sent, &ended)).unwrap());
    wait_for(chat.end_poll(id)).unwrap();
    timeline.apply(wait_for(chat.votes(id)).unwrap());
    assert_eq!(known(&timeline), (1, None));
    while timeline.messages().len() < 2 {
        hear(&chat, &mut news, &mut timeline, "guild_message_new");
    }
    let Body::PollEnded { poll: text, votes, .. } = &timeline.messages()[1].body else {
        panic!("it hasn't ended")
    };
    assert_eq!((text.as_deref(), votes.len()), (Some(&*ended), 1));
}

#[test]
fn goes_to_a_message_from_long_ago() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let guild = wait_for(ann.server.post("guilds", &json!({ "name": "Games" })).send::<Value>());
    let chat = ann.chats.channel(guild.unwrap()["channels"][0]["id"].as_i64().unwrap());
    let sent: Vec<i64> = (0..120)
        .map(|number| {
            let nonce = format!("a-nonce-for-number-{number}");
            let sent = wait_for(chat.send(&nonce, &number.to_string(), None)).unwrap();
            sent.id.stored().unwrap()
        })
        .collect();
    let mut timeline = chat.timeline();
    let newest = wait_for(chat.page(None)).unwrap();
    timeline.older(newest.messages, newest.has_more);
    assert_eq!(ids(&timeline), sent[70..]);

    let (page, has_newer) = wait_for(chat.page_around(sent[40])).unwrap().unwrap();
    assert!(page.has_more && has_newer);
    timeline.around(page, has_newer);
    assert_eq!(ids(&timeline), sent[16..66]);
    let (page, has_newer) = wait_for(chat.page_after(timeline.latest().unwrap())).unwrap();
    timeline.newer(page, has_newer);
    assert_eq!((ids(&timeline).len(), timeline.has_newer()), (100, true));
    let (page, has_newer) = wait_for(chat.page_after(timeline.latest().unwrap())).unwrap();
    timeline.newer(page, has_newer);
    assert_eq!((ids(&timeline), timeline.has_newer()), (sent[16..].to_vec(), false));
    let older = wait_for(chat.page(timeline.oldest())).unwrap();
    timeline.older(older.messages, older.has_more);
    assert_eq!((ids(&timeline), timeline.has_more), (sent.clone(), false));

    // At either end.
    let (page, has_newer) = wait_for(chat.page_around(sent[0])).unwrap().unwrap();
    assert_eq!((page.messages.len(), page.has_more, has_newer), (26, false, true));
    let (page, has_newer) = wait_for(chat.page_around(sent[119])).unwrap().unwrap();
    assert_eq!((page.messages.len(), page.has_more, has_newer), (25, true, false));
}

#[test]
fn a_thread_and_what_it_was_started_from() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let guild: Value =
        wait_for(ann.server.post("guilds", &json!({ "name": "Games" })).send()).unwrap();
    let general = guild["channels"][0]["id"].as_i64().unwrap();
    let chat = ann.chats.channel(general);
    let (_live, mut news) = ann.live();
    let mut timeline = chat.timeline();
    let first = wait_for(chat.send("a-nonce-of-anns-1", "shall we?", None)).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_message_new");
    let thread_of = |timeline: &Timeline, at: usize| {
        timeline.messages()[at].plain.as_ref().unwrap().thread.clone()
    };
    assert_eq!(thread_of(&timeline, 0), None);

    let started = wait_for(create_thread(&ann.server, general, " Trip ", first.id.stored()));
    let started = started.unwrap();
    assert_eq!((&*started.name, started.joined, started.message_count), ("Trip", true, 0));
    hear(&chat, &mut news, &mut timeline, "guild_thread_update");
    assert_eq!(thread_of(&timeline, 0).unwrap().id, started.id);
    let (thread, from) = wait_for(ann.chats.thread(started.id)).unwrap();
    assert_eq!((&thread, from.unwrap().body), (&started, first.body.clone()));

    // What's written there is counted under the message, and isn't in the channel.
    let inside = ann.chats.channel(started.id);
    wait_for(inside.send("a-nonce-of-anns-2", "in July", None)).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_thread_update");
    let counted = thread_of(&timeline, 0).unwrap().message_count;
    assert_eq!((counted, timeline.messages().len()), (1, 1));
    let page = wait_for(chat.page(None)).unwrap();
    assert_eq!(page.messages[0].plain.as_ref().unwrap().thread.as_ref().unwrap().message_count, 1);

    assert_eq!(wait_for(rename_thread(&ann.server, started.id, "July")).unwrap().name, "July");
    assert!(wait_for(archive_thread(&ann.server, started.id, true)).unwrap().archived);
    assert!(!wait_for(archive_thread(&ann.server, started.id, false)).unwrap().archived);
    wait_for(follow_thread(&ann.server, started.id, false)).unwrap();

    // By itself, which is told of in the channel.
    let alone = wait_for(create_thread(&ann.server, general, "Aside", None)).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_message_new");
    assert_eq!(timeline.messages()[1].body, Body::Thread("Aside".into()));
    assert!(wait_for(ann.chats.thread(alone.id)).unwrap().1.is_none());
    let all = wait_for(ask_threads(&ann.server, general)).unwrap();
    let mut all: Vec<_> = all.iter().map(|it| (it.id, it.joined)).collect();
    all.sort_unstable();
    assert_eq!(all, [(started.id, false), (alone.id, true)]);

    wait_for(delete_thread(&ann.server, started.id)).unwrap();
    hear(&chat, &mut news, &mut timeline, "guild_thread_delete");
    assert_eq!(thread_of(&timeline, 0), None);
}

#[test]
fn a_guild_is_searched_by_the_server() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let guild = wait_for(ann.server.post("guilds", &json!({ "name": "Games" })).send::<Value>());
    let guild = guild.unwrap();
    let (id, general) =
        (guild["id"].as_i64().unwrap(), guild["channels"][0]["id"].as_i64().unwrap());
    let body = json!({ "name": "other", "categoryId": guild["channels"][0]["category_id"] });
    let other = ann.server.post(format!("guilds/{id}/channels"), &body).send::<Value>();
    let other = wait_for(other).unwrap()["id"].as_i64().unwrap();
    let say = |channel: i64, number: usize, text: &str| {
        let nonce = format!("a-nonce-for-number-{number}");
        let sent = wait_for(ann.chats.channel(channel).send(&nonce, text, None)).unwrap();
        sent.id.stored().unwrap()
    };
    let all: Vec<i64> = (0..30).map(|number| say(general, number, "pizza & cake")).collect();
    let there = say(other, 30, &format!("pizza, {LINK}"));

    let find = |wanted: &Wanted, newest_first, after| {
        let found = wait_for(ann.chats.search_guild(id, wanted, newest_first, after)).unwrap();
        let ids = found.messages.iter().map(|(channel, one)| (*channel, one.id.stored().unwrap()));
        (found.count, ids.collect::<Vec<_>>())
    };
    let pizza = Wanted { words: "piz".into(), ..Wanted::default() };
    let (count, first) = find(&pizza, true, 0);
    assert_eq!((count, first.len(), first[0]), (31, 25, (other, there)));
    let (_, more) = find(&pizza, true, 25);
    assert_eq!((more.len(), more[5]), (6, (general, all[0])));
    assert_eq!(find(&pizza, false, 0).1[0], (general, all[0]));
    let wanted = Wanted { channels: vec![other], ..pizza.clone() };
    assert_eq!(find(&wanted, true, 0), (1, vec![(other, there)]));
    let wanted = Wanted { has: HAS[0].1, ..Wanted::default() };
    assert_eq!(find(&wanted, true, 0), (1, vec![(other, there)]));
    let wanted = Wanted { words: "zebra".into(), ..Wanted::default() };
    assert_eq!(find(&wanted, true, 0), (0, vec![]));
}
