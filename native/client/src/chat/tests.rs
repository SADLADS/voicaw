//! Chats on a throwaway server, with today's app as the others in them; and a server that lies.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use reqwest::Method;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use super::group::Detail;
use super::message::Row;
use super::*;
use crate::attachment::{Known, Source};
use crate::device::Keyring;
use crate::directory;
use crate::encryption::{Embed, Kind};
use crate::outside::a_site::site;
use crate::server::{Live, News, Presence, wait_for};
use crate::throwaway::Throwaway;
use crate::throwaway::chats::Today;

mod channels;

const PASSWORD: &str = "correct horse";

/// The native app with somebody logged in.
struct Native {
    folder: PathBuf,
    server: Server,
    session: Session,
    chats: Chats,
}

impl Drop for Native {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Native {
    fn new(throwaway: &Throwaway, username: &str) -> Self {
        let (server, session) = throwaway.log_in(username, PASSWORD).unwrap();
        let folder = std::env::temp_dir().join(format!(
            "voicaw-chats-{username}-{}-{}",
            std::process::id(),
            throwaway.port
        ));
        let _ = fs::remove_dir_all(&folder);
        let chats = Self::chats(&folder, &server, &session);
        Self { folder, server, session, chats }
    }

    fn chats(folder: &std::path::Path, server: &Server, session: &Session) -> Chats {
        let device = Arc::new(Device::open(folder, &Keyring::None).unwrap());
        Chats::new(server, session, &device, (true, true)).unwrap()
    }

    /// The app's closed and started.
    fn start_again(&mut self) {
        self.chats = Self::chats(&self.folder, &self.server, &self.session);
    }

    fn befriend(&self, today: &mut Today) {
        let path = format!("friends/{}", today.id);
        wait_for(self.server.ask(Method::PUT, path).done()).unwrap();
        today.does(json!(["befriend", self.session.account.id]));
    }

    fn person(&self, id: i64) -> Person {
        let people = wait_for(self.chats.people()).unwrap();
        people.into_iter().find(|person| person.id == id).unwrap()
    }

    fn direct(&self, id: i64) -> Chat {
        wait_for(self.chats.direct(self.person(id))).unwrap().unwrap()
    }

    fn row(&self, group: &str) -> GroupRow {
        let groups = wait_for(self.chats.groups()).unwrap();
        groups.into_iter().find(|row| row.id == group).unwrap()
    }

    /// Once it's connected.
    fn live(&self) -> (Live, UnboundedReceiver<News>) {
        let (live, mut news) = Live::start(&self.server, Presence::default());
        let first = wait_for(async { timeout(Duration::from_secs(10), news.recv()).await });
        assert!(first.is_ok_and(|first| first.is_some()));
        (live, news)
    }

    fn look(&self, group: &str) -> Option<(String, Option<Vec<u8>>)> {
        let (name, picture) = wait_for(self.chats.group_look(&self.row(group))).unwrap()?;
        let open = |picture| wait_for(self.chats.group_picture(group, picture)).unwrap();
        Some((name, picture.map(open)))
    }
}

fn page(chat: &Chat) -> Vec<Message> {
    wait_for(chat.page(None)).unwrap().messages
}

/// `[id, text]` of each, as `Today::texts`.
fn texts<'a>(messages: impl IntoIterator<Item = &'a Message>) -> Vec<Value> {
    let texts = messages.into_iter().filter_map(|message| {
        let text = message.body.text()?;
        Some(json!([message.id.stored(), &**text]))
    });
    texts.collect()
}

/// Applies what happens to the chat until this has.
fn hear(chat: &Chat, news: &mut UnboundedReceiver<News>, timeline: &mut Timeline, until: &str) {
    wait_for(async {
        loop {
            let news = timeout(Duration::from_secs(10), news.recv()).await;
            let Ok(Some(News::Event { kind, body })) = news else { panic!("no {until}") };
            if let Some(heard) = chat.hear(&kind, &body, timeline)
                && let Some(change) = chat.open(heard).await.unwrap()
            {
                timeline.apply(change);
            }
            if kind == until {
                return;
            }
        }
    });
}

/// Who does next, and in which chat.
fn typing(news: &mut UnboundedReceiver<News>) -> (String, i64) {
    wait_for(async {
        loop {
            let news = timeout(Duration::from_secs(10), news.recv()).await.unwrap().unwrap();
            if let Some(typing) = news.typing() {
                return typing;
            }
        }
    })
}

fn react(chat: &Chat, message: &Message, emoji: &str) -> Change {
    wait_for(chat.react(message, emoji)).unwrap()
}

/// By a page on this computer, which only a test may ask.
fn makes_previews(chat: &Chat) {
    let (site, asked) = site(|_| {
        let page = "<title>A page</title><meta name=description content=Words>";
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n";
        format!("{head}{page}").into()
    });
    let text = format!("{site}/a `{site}/code` {site}/cat.png https://youtu.be/dQw4w9WgXcQ");
    let sent = wait_for(chat.send("a-nonce-for-pages-1", &text, None)).unwrap();
    let Some(Change::Embeds { embeds, .. }) = wait_for(chat.preview(&sent)).unwrap() else {
        panic!("a preview");
    };
    assert_eq!(embeds[0].description.as_deref(), Some("Words"));
    let read = || page(chat).into_iter().find(|message| message.id == sent.id).unwrap();
    assert_eq!((read().embeds, asked.try_iter().count()), (embeds, 1));
    // An edit takes them away, until they're made for the new text.
    let Change::Edited(edit) = wait_for(chat.edit(&sent, &format!("now {site}/b"))).unwrap() else {
        panic!("an edit");
    };
    assert!(read().embeds.is_empty());
    assert!(wait_for(chat.preview(&sent.with(&edit))).unwrap().is_some());
    assert_eq!(read().embeds[0].url, format!("{site}/b"));
    let sent = wait_for(chat.send("a-nonce-for-pages-2", "no links", None)).unwrap();
    assert!(wait_for(chat.preview(&sent)).unwrap().is_none());
}

fn shows_links(chat: &Chat, timeline: &mut Timeline) {
    let url = "https://example.com/page";
    let sent = wait_for(chat.send("a-nonce-for-a-link-1", &format!("look: {url}"), None)).unwrap();
    let embed = Embed {
        kind: Kind::Article,
        url: url.into(),
        title: Some("A page".into()),
        description: None,
        colour: Some(0x00_33_66),
        site: None,
        image: None,
        thumbnail: None,
        video: None,
    };
    let change = wait_for(chat.set_embeds(&sent, vec![embed.clone()])).unwrap().unwrap();
    timeline.sent("a-nonce-for-a-link-1", sent.clone());
    assert!(timeline.apply(change.clone()));
    let id = sent.id.stored().unwrap();
    assert_eq!(timeline.find(id).unwrap().embeds, std::slice::from_ref(&embed));
    let read = |chat: &Chat| page(chat).into_iter().find(|message| message.id == sent.id).unwrap();
    assert_eq!(read(chat).embeds, [embed]);
    // They were of the old text.
    timeline.apply(wait_for(chat.edit(&sent, "nothing")).unwrap());
    assert!(!timeline.apply(change));
    assert!(timeline.find(id).unwrap().embeds.is_empty() && read(chat).embeds.is_empty());
}

#[test]
fn messages_that_overtake_each_other() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let notes = ann.chats.notes().unwrap();
    let stored = |id: i64, nonce: &str| {
        let draft = notes.draft(nonce, "ok", None);
        Message { id: Id::Stored(id), nonce: Some(nonce.into()), ..draft }
    };
    let seen = |timeline: &Timeline| -> Vec<_> {
        let messages = timeline.messages().iter();
        messages.map(|one| (one.id.stored(), one.nonce.as_deref().map(String::from))).collect()
    };
    let mut timeline = Timeline::default();
    timeline.sending(notes.draft("first", "ok", None));
    timeline.sending(notes.draft("second", "ok", None));
    timeline.sent("second", stored(2, "second"));
    let first = (None, Some("first".to_owned()));
    let second = (Some(2), Some("second".to_owned()));
    assert_eq!(seen(&timeline), [second.clone(), first]);
    // The server tells of the first before it answers.
    let told = Message { nonce: None, ..stored(1, "") };
    timeline.apply(Change::New(Box::new(told)));
    timeline.sent("first", stored(1, "first"));
    assert_eq!(seen(&timeline), [(Some(1), Some("first".to_owned())), second]);
}

#[test]
fn direct_messages_and_notes() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    throwaway.register("ben", PASSWORD);
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    let chat = ann.direct(ben.id);
    assert_eq!(chat.trust(), Some(Trust::Trusted));
    let (_live, mut news) = ann.live();

    // There, and what's come of it, is here at once.
    let mut timeline = Timeline::default();
    timeline.sending(chat.draft("a-nonce-of-its-own-1", "hello Zoë 🐴\n*two* lines", None));
    let sent = chat.send("a-nonce-of-its-own-1", "hello Zoë 🐴\n*two* lines", None);
    let first = wait_for(sent).unwrap();
    hear(&chat, &mut news, &mut timeline, "new_dm");
    timeline.sent("a-nonce-of-its-own-1", first.clone());
    let id = first.id.stored().unwrap();
    assert_eq!(timeline.messages().len(), 1);
    let shown = &timeline.messages()[0];
    assert_eq!(
        (shown.id.stored(), shown.nonce.as_deref()),
        (Some(id), Some("a-nonce-of-its-own-1"))
    );
    // Sent again, as after a lost answer: it's the same.
    let again = chat.send("a-nonce-of-its-own-1", "hello Zoë 🐴\n*two* lines", None);
    assert_eq!(wait_for(again).unwrap().id, first.id);
    assert_eq!(ben.texts(&json!(me)), [json!([id, "hello Zoë 🐴\n*two* lines"])]);

    let answer = ben.number(json!(["write", me, "and an answer", id]));
    hear(&chat, &mut news, &mut timeline, "new_dm");
    let shown = timeline.find(answer).unwrap().clone();
    let parent = shown.parent.as_ref().unwrap();
    assert_eq!((parent.id, parent.by, &parent.body), (id, Some(me), &Some(first.body.clone())));
    assert_eq!((shown.by, &*shown.by_name, shown.is_misplaced), (ben.id, "ben", false));
    assert_eq!(wait_for(chat.mark_read(answer)).unwrap(), Some(answer));
    assert_eq!(wait_for(chat.mark_read(answer)).unwrap(), None);

    // Who's typing, from both sides. Ben's app isn't told here, so that he hears of it as himself.
    ben.does(json!(["typing", me]));
    assert_eq!(typing(&mut news), (chat.id(), ben.id));
    let him = Native::new(&throwaway, "ben");
    let (_his, mut his_news) = him.live();
    assert!(!wait_for(chat.tell_typing()));
    assert!(wait_for(chat.tell_typing()), "it's too soon");
    assert_eq!(typing(&mut his_news), (me.to_string(), me));

    // What's typed stays until it's sent.
    chat.keep_typed("not done");
    assert_eq!(
        (ann.direct(ben.id).typed(), ann.chats.notes().unwrap().typed()),
        ("not done".into(), String::new())
    );
    chat.keep_typed(" ");
    assert_eq!(chat.typed(), "");

    // Edits, reactions and pins, from both sides.
    ben.does(json!(["react", me, id, me, "🎉"]));
    hear(&chat, &mut news, &mut timeline, "reaction_add");
    let reaction = &timeline.find(id).unwrap().reactions[0];
    assert_eq!((reaction.by, &*reaction.emoji), (ben.id, "🎉"));
    let mine = react(&chat, &shown, "👍");
    let Change::Reacted { reaction, .. } = &mine else { panic!() };
    let mine_id = reaction.id;
    timeline.apply(mine);
    let read = ben.does(json!(["read", me]));
    assert_eq!(read[1]["reactions"][0]["emoji"], "👍");
    timeline.apply(wait_for(chat.unreact(answer, mine_id)).unwrap());
    assert!(timeline.find(answer).unwrap().reactions.is_empty());
    let edited = wait_for(chat.edit(timeline.find(id).unwrap(), "hello again")).unwrap();
    assert!(timeline.apply(edited));
    let read = ben.does(json!(["read", me]));
    assert_eq!(
        (&read[0]["plaintext"], &read[0]["misplaced"]),
        (&json!("hello again"), &Value::Null)
    );
    let lone = ben.number(json!(["write", me, "one"]));
    ben.does(json!(["edit", me, lone, "one, edited"]));
    hear(&chat, &mut news, &mut timeline, "new_dm");
    // Ours is told to this device, too.
    hear(&chat, &mut news, &mut timeline, "edit_dm");
    let shown = timeline.find(lone).unwrap();
    assert_eq!((&shown.body, shown.is_misplaced), (&Body::Text("one, edited".into()), false));
    let versions = wait_for(chat.versions(shown)).unwrap();
    let said: Vec<_> = versions.iter().map(|one| (&one.body, one.is_edited)).collect();
    assert_eq!(said, [(&Body::Text("one".into()), false)]);
    timeline.apply(wait_for(chat.set_pinned(answer, true)).unwrap());
    assert_eq!(timeline.find(answer).unwrap().pin.unwrap().by, Some(me));
    let pinned = wait_for(chat.pins()).unwrap();
    assert_eq!(texts(&pinned), [json!([answer, "and an answer"])]);

    // The same as asking for all of it.
    let asked = page(&chat);
    for (asked, kept) in asked.iter().zip(timeline.messages()) {
        assert_eq!(
            (&asked.id, &asked.body, &asked.reactions),
            (&kept.id, &kept.body, &kept.reactions)
        );
        assert_eq!((asked.is_misplaced, asked.is_edited), (false, kept.is_edited));
    }
    assert!(asked.iter().any(|message| message.body == Body::Pinned));
    ben.does(json!(["delete", lone]));
    hear(&chat, &mut news, &mut timeline, "delete_dm");
    assert!(timeline.find(lone).is_none());

    shows_links(&chat, &mut timeline);

    makes_previews(&chat);

    // Notes, on this device and today's.
    let notes = ann.chats.notes().unwrap();
    let note = wait_for(notes.send("a-nonce-of-its-own-2", "milk", None)).unwrap();
    react(&notes, &note, "🥛");
    let mut today = throwaway.todays_app("ann", PASSWORD);
    let more = today.number(json!(["write", me, "bread"]));
    let read = today.does(json!(["read", me]));
    assert_eq!(
        (&read[0]["plaintext"], &read[0]["reactions"][0]["emoji"]),
        (&json!("milk"), &json!("🥛"))
    );
    assert_eq!(texts(&page(&notes)), [json!([note.id.stored(), "milk"]), json!([more, "bread"])]);
    assert_eq!(wait_for(notes.mark_read(more)).unwrap(), None);
}

/// With a bot, which the server reads along with.
#[test]
fn a_bots_chat() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    let post = |path: &str, body: Value| -> Value {
        wait_for(ann.server.post(path, &body).send()).unwrap()
    };
    let guild = post("guilds", json!({ "name": "Games" }));
    let made = post("applications", json!({ "name": "Chess" }));
    let let_in = json!({ "client_id": made["id"].to_string().trim_matches('"'), "guild_id": guild["id"], "permissions": "3072" });
    post("oauth2/authorize", let_in);
    // What its maker's program asks.
    let http = reqwest::Client::new();
    let bot = |method: Method, path: String, body: Value| -> Value {
        let url = format!("{}/api/v10/{path}", throwaway.address());
        let token = format!("Bot {}", made["token"].as_str().unwrap());
        let request = http.request(method, url).header("Authorization", token);
        let request = if body.is_null() {
            request
        } else {
            request.header("Content-Type", "application/json").body(body.to_string())
        };
        wait_for(async {
            let answer = request.send().await.unwrap();
            assert!(answer.status().is_success(), "{path}: {}", answer.status());
            serde_json::from_slice(&answer.bytes().await.unwrap()).unwrap_or_default()
        })
    };
    let (_live, mut news) = ann.live();
    let with = json!({ "recipient_id": me.to_string() });
    let channel = bot(Method::POST, "users/@me/channels".into(), with);
    let channel = channel["id"].as_str().unwrap().to_owned();
    let bots = wait_for(ann.server.get("bot-dms").send::<Value>()).unwrap();
    let (id, bot_id) = (bots[0]["id"].as_i64().unwrap(), bots[0]["bot"]["id"].as_i64().unwrap());
    let started = wait_for(directory::message_bot(&ann.server, bot_id)).unwrap();
    assert_eq!(started["id"].as_i64(), Some(id));

    let chat = ann.chats.bot(id);
    let mut timeline = Timeline::default();
    let turn = json!({ "content": "Your move https://a.test/cat.png", "embeds": [{ "title": "Chess", "color": 255 }] });
    let sent = bot(Method::POST, format!("channels/{channel}/messages"), turn);
    hear(&chat, &mut news, &mut timeline, "bot_dm_message_new");
    let shown = timeline.messages()[0].clone();
    let place = ann.server.place();
    let panels = &shown.plain.as_ref().unwrap().panels;
    assert_eq!((shown.by, panels[0].colour, shown.previews(place)), (bot_id, Some(255), vec![]));

    let text = "On it: https://voicaw.com/invite/cool";
    timeline.sending(chat.draft("a-nonce-for-a-bot-1", text, None));
    let mine = wait_for(chat.send("a-nonce-for-a-bot-1", text, None)).unwrap();
    hear(&chat, &mut news, &mut timeline, "bot_dm_message_new");
    timeline.sent("a-nonce-for-a-bot-1", mine.clone());
    assert_eq!((mine.by, &mine.body), (me, &Body::Text(text.into())));
    timeline.apply(wait_for(chat.edit(&mine, "Done")).unwrap());
    let kept = timeline.messages()[1].clone();
    assert_eq!(
        (&kept.body, kept.is_edited, kept.nonce.as_deref()),
        (&Body::Text("Done".into()), true, Some("a-nonce-for-a-bot-1"))
    );
    let edit = json!({ "content": "Mate", "embeds": [] });
    let path = format!("channels/{channel}/messages/{}", sent["id"].as_str().unwrap());
    bot(Method::PATCH, path.clone(), edit);
    // Ours is told to this device, too.
    hear(&chat, &mut news, &mut timeline, "bot_dm_message_edit");
    hear(&chat, &mut news, &mut timeline, "bot_dm_message_edit");
    let shown = timeline.messages()[0].clone();
    assert!(shown.plain.as_ref().unwrap().panels.is_empty() && shown.is_edited);
    assert_eq!(texts(&page(&chat)), texts(timeline.messages().iter().map(|one| &**one)));

    // There's nothing of these.
    assert!(wait_for(chat.react(&shown, "👍")).is_err() && wait_for(chat.pins()).is_err());
    assert!(wait_for(chat.preview(&kept)).unwrap().is_none() && chat.follow().is_none());
    assert!(!wait_for(chat.tell_typing()));
    wait_for(chat.mark_read(kept.id.stored().unwrap())).unwrap();

    timeline.apply(wait_for(chat.delete(kept.id.stored().unwrap())).unwrap());
    bot(Method::DELETE, path, Value::Null);
    hear(&chat, &mut news, &mut timeline, "bot_dm_message_delete");
    hear(&chat, &mut news, &mut timeline, "bot_dm_message_delete");
    assert!(timeline.messages().is_empty());
    wait_for(directory::delete_conversation(&ann.server, id)).unwrap();
    assert!(wait_for(chat.page(None)).is_err());
}

#[test]
fn a_long_chat_and_what_was_missed() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let notes = ann.chats.notes().unwrap();
    let write = |from: usize, to: usize| {
        for number in from..to {
            let nonce = format!("a-nonce-for-number-{number}");
            wait_for(notes.send(&nonce, &number.to_string(), None)).unwrap();
        }
    };
    let numbers = |timeline: &Timeline| -> Vec<usize> {
        let texts = timeline.messages().iter().map(|message| message.body.text().unwrap().parse());
        texts.map(Result::unwrap).collect()
    };
    write(0, 60);
    let mut timeline = Timeline::default();
    let newest = wait_for(notes.page(None)).unwrap();
    timeline.older(newest.messages, newest.has_more);
    assert!(timeline.has_more);
    let older = wait_for(notes.page(timeline.oldest())).unwrap();
    timeline.older(older.messages, older.has_more);
    assert!(!timeline.has_more);
    assert_eq!(numbers(&timeline), (0..60).collect::<Vec<_>>());

    // A few were missed, one's gone, and one's still on its way.
    write(60, 63);
    let gone = timeline.messages()[55].id.stored().unwrap();
    wait_for(notes.delete(gone)).unwrap();
    timeline.sending(notes.draft("a-nonce-for-later", "100", None));
    let before = timeline.messages()[40].clone();
    let missed = wait_for(notes.page(None)).unwrap();
    let added = timeline.newest(missed.messages, missed.has_more);
    assert_eq!(added.len(), 3);
    assert!(Arc::ptr_eq(&before, &timeline.messages()[40]));
    let there: Vec<_> = (0..63).filter(|number| *number != 55).chain([100]).collect();
    assert_eq!(numbers(&timeline), there);
    timeline.not_sent("a-nonce-for-later");

    // More than a page was.
    write(63, 120);
    let missed = wait_for(notes.page(None)).unwrap();
    timeline.newest(missed.messages, missed.has_more);
    assert!(timeline.has_more);
    assert_eq!(numbers(&timeline), (70..120).collect::<Vec<_>>());
}

#[test]
fn groups() {
    let throwaway = Throwaway::start();
    for username in ["ann", "ben", "cat"] {
        throwaway.register(username, PASSWORD);
    }
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let mut cat = throwaway.todays_app("cat", PASSWORD);
    let mut ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    let others = vec![ann.person(ben.id), ann.person(cat.id)];

    ann.befriend(&mut ben);
    ann.befriend(&mut cat);
    ben.does(json!(["befriend", cat.id]));
    cat.does(json!(["befriend", ben.id]));

    // Made here, read there.
    let id = wait_for(ann.chats.new_group(others, "  The  crew ")).unwrap();
    let group = json!(id);
    assert_eq!(ben.does(json!(["look", id])), json!({ "name": "The  crew", "picture": null }));
    assert_eq!(ben.does(json!(["members", id])), json!([me, ben.id, cat.id]));
    let chat = wait_for(ann.chats.group(&id)).unwrap();
    let (_live, mut news) = ann.live();
    let mut timeline = Timeline::default();
    let first = wait_for(chat.send("a-nonce-of-its-own-1", "hi all", None)).unwrap();
    let one = first.id.stored().unwrap();
    assert!(!first.is_unsigned && !first.is_misplaced);
    let answer = ben.number(json!(["writeGroup", id, "hi ann", one]));
    timeline.older(page(&chat), false);
    ben.does(json!(["editGroup", id, answer, "hi Ann"]));
    hear(&chat, &mut news, &mut timeline, "group_dm_message_edit");
    ben.does(json!(["reactGroup", id, one, "🎉"]));
    hear(&chat, &mut news, &mut timeline, "group_dm_reaction_add");
    assert_eq!(&*timeline.find(one).unwrap().reactions[0].emoji, "🎉");
    let shown = timeline.find(answer).unwrap().clone();
    assert_eq!((&shown.body, shown.is_misplaced), (&Body::Text("hi Ann".into()), false));
    assert_eq!(shown.parent.as_ref().unwrap().body, Some(first.body.clone()));
    react(&chat, &shown, "👍");
    let edit = wait_for(chat.edit(&first, "hi everybody")).unwrap();
    timeline.apply(edit);
    let read = cat.does(json!(["readGroup", id]));
    assert_eq!(read[0]["text"], "hi everybody");
    assert_eq!((&read[0]["verified"], &read[0]["misplaced"]), (&json!(true), &json!(false)));
    let reaction = json!({ "emoji": "👍", "signed": true, "verified": true });
    assert_eq!(read[1]["reactions"], json!([reaction]));

    shows_links(&chat, &mut timeline);

    makes_previews(&chat);

    // Names and pictures.
    cat.does(json!(["rename", id, "Cats"]));
    hear(&chat, &mut news, &mut timeline, "group_dm_update");
    hear(&chat, &mut news, &mut timeline, "group_dm_message_new");
    let renamed = timeline.messages().last().unwrap().clone();
    assert_eq!((renamed.by, &renamed.body), (cat.id, &Body::Renamed(Some("Cats".into()))));
    assert_eq!(ann.look(&id), Some(("Cats".into(), None)));
    wait_for(ann.chats.set_group_picture(&id, Some(vec![1, 2, 3]))).unwrap();
    assert_eq!(cat.does(json!(["look", id])), json!({ "name": "Cats", "picture": [1, 2, 3] }));
    ben.does(json!(["setPicture", id, [4, 5]]));
    assert_eq!(ann.look(&id), Some(("Cats".into(), Some(vec![4, 5]))));
    wait_for(ann.chats.rename_group(&id, "Dogs")).unwrap();
    assert_eq!(ben.does(json!(["look", id])), json!({ "name": "Dogs", "picture": [4, 5] }));
    let last = page(&chat).pop().unwrap();
    assert_eq!(last.body, Body::Renamed(Some("Dogs".into())));

    // Whoever's gone can't read on; the next key's made by whoever writes first.
    let before = chat.as_group().unwrap();
    let epoch = wait_for(ann.chats.epoch_now(before.clone())).unwrap().0;
    cat.does(json!(["leave", id]));
    let group_now = wait_for(ann.chats.open_group(&id)).unwrap();
    assert!(!group_now.is_still_private(epoch) && before.is_still_private(epoch));
    assert_eq!(group_now.members().collect::<Vec<_>>(), [me, ben.id]);
    let later = wait_for(chat.send("a-nonce-of-its-own-2", "without cat", None)).unwrap();
    assert!(later.epoch > Some(epoch));
    assert!(ben.texts(&group).contains(&json!([later.id.stored(), "without cat"])));
    assert!(cat.try_to(json!(["readGroup", id])).is_err());
    // She's back, by ben's hand, and reads from then on.
    ben.does(json!(["add", id, cat.id]));
    let theirs = ben.number(json!(["writeGroup", id, "cat's back"]));
    assert_eq!(texts(&page(&chat)).last(), Some(&json!([theirs, "cat's back"])));
    assert_eq!(cat.texts(&group).last(), Some(&json!([theirs, "cat's back"])));
    assert_eq!(cat.does(json!(["look", id]))["name"], "Dogs");
    wait_for(ann.chats.remove_from_group(&id, cat.id)).unwrap();
    wait_for(ann.chats.add_to_group(&id, ann.person(cat.id))).unwrap();
    let mine = wait_for(chat.send("a-nonce-of-its-own-3", "all here", None)).unwrap();
    assert_eq!(cat.texts(&group).last(), Some(&json!([mine.id.stored(), "all here"])));

    // Started again, it's all there still, and leaving's the end of it.
    ann.start_again();
    let chat = wait_for(ann.chats.group(&id)).unwrap();
    assert_eq!(chat.as_group().unwrap().name(), Some("Dogs"));
    assert_eq!(texts(&page(&chat)).last(), Some(&json!([mine.id.stored(), "all here"])));
    let last = ben.number(json!(["writeGroup", id, "one more"]));
    assert_eq!(wait_for(chat.mark_read(last)).unwrap(), Some(last));
    assert_eq!(wait_for(chat.mark_read(last)).unwrap(), None);
    assert!(wait_for(ann.chats.leaving(&id)).unwrap()["signature"].is_string());
    wait_for(ann.chats.leave_group(&id)).unwrap();
    assert!(wait_for(ann.chats.groups()).unwrap().is_empty());
    assert_eq!(ben.does(json!(["members", id])), json!([ben.id, cat.id]));
}

#[test]
fn chats_without_a_connection() {
    let mut throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    throwaway.register("ben", PASSWORD);
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let mut ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    ann.befriend(&mut ben);
    throwaway.register("cat", PASSWORD);
    let mut cat = throwaway.todays_app("cat", PASSWORD);
    ann.befriend(&mut cat);
    cat.does(json!(["befriend", ben.id]));
    ben.does(json!(["befriend", cat.id]));
    let others = vec![ann.person(ben.id), ann.person(cat.id)];
    let id = wait_for(ann.chats.new_group(others, "Us")).unwrap();
    let group = wait_for(ann.chats.group(&id)).unwrap();
    let mine = wait_for(group.send("a-nonce-of-its-own-1", "in the group", None)).unwrap();
    let grouped = page(&group);
    wait_for(group.follow().unwrap().save(grouped.iter().cloned().map(Arc::new).collect(), true))
        .unwrap();

    let chat = ann.direct(ben.id);
    let first = ben.number(json!(["write", me, "zero"]));
    for number in 1..70 {
        ben.number(json!(["write", me, number.to_string()]));
    }
    ben.does(json!(["react", me, first + 69, ben.id, "🎉"]));
    let all = |chat: &Chat| {
        let mut timeline = Timeline::default();
        loop {
            let page = wait_for(chat.page(timeline.oldest())).unwrap();
            let is_last = !page.has_more;
            timeline.older(page.messages, page.has_more);
            if is_last {
                return timeline.messages().to_vec();
            }
        }
    };
    let there = all(&chat);
    assert_eq!(there.len(), 70);
    // The server's page takes the place of what was kept: what's older or gone doesn't stay.
    let mut shown = Timeline::default();
    shown.older(there.iter().map(|message| Message::clone(message)).collect(), false);
    let mut page_now = page(&chat);
    page_now.remove(7);
    let expected: Vec<_> = page_now.iter().map(|message| message.id.clone()).collect();
    shown.replace(page_now, true);
    let ids: Vec<_> = shown.messages().iter().map(|message| message.id.clone()).collect();
    assert!(ids == expected && shown.has_more);
    let mut following = chat.follow().unwrap();
    wait_for(following.save(there[20..].to_vec(), false)).unwrap();
    let kept = |chat: &Chat, before| wait_for(chat.kept_page(before)).unwrap().unwrap();
    let newest = kept(&chat, None);
    assert_eq!((newest.messages.len(), newest.has_more), (50, false));
    wait_for(following.save(there.clone(), true)).unwrap();
    let newest = kept(&chat, None);
    assert!(newest.has_more);
    let as_kept = |message: &Message| Message { content: "".into(), ..message.clone() };
    let expected: Vec<_> = there[20..].iter().map(|message| as_kept(message)).collect();
    assert_eq!(newest.messages, expected);
    assert_eq!(&*expected[49].reactions[0].emoji, "🎉");
    assert_eq!(kept(&chat, Some(first + 20)).messages.len(), 20);

    // What's deleted while it's shown goes at once; what is while it isn't, when it's opened again.
    let mut fewer = there.clone();
    let gone = fewer.remove(65).id.stored().unwrap();
    ben.does(json!(["delete", gone]));
    wait_for(following.save(fewer.clone(), true)).unwrap();
    assert!(kept(&chat, None).messages.iter().all(|message| message.id != Id::Stored(gone)));
    ben.does(json!(["edit", me, first + 3, "three"]));
    let latest = page(&chat).into_iter().map(Arc::new).collect();
    wait_for(chat.follow().unwrap().save(latest, false)).unwrap();
    let older = kept(&chat, Some(first + 19));
    assert!(older.messages.is_empty() && !older.has_more);
    wait_for(chat.follow().unwrap().save(all(&chat), true)).unwrap();
    assert_eq!(kept(&chat, Some(first + 20)).messages[3].body, Body::Text("three".into()));

    // The server's gone, and the app's started again.
    let looked = Wanted { words: "th".into(), ..Wanted::default() };
    let find = |chat: &Chat| wait_for(chat.search(looked.clone(), 25, true, false, |_| {}));
    assert_eq!(find(&chat).unwrap().first[0].id, first + 3);
    let (people, groups) = (wait_for(ann.chats.people()), wait_for(ann.chats.groups()));
    let (people, groups) = (people.unwrap().len(), groups.unwrap().len());
    throwaway.stop();
    // Whatever has them open still has the files.
    drop((chat, group, following));
    ann.start_again();
    assert_eq!(wait_for(ann.chats.people()).unwrap().len(), people);
    assert_eq!(wait_for(ann.chats.groups()).unwrap().len(), groups);
    let chat = ann.direct(ben.id);
    let refused = wait_for(chat.page(None));
    assert!(matches!(refused, Err(Trouble::Server(failure)) if failure.is_unreachable()));
    let read = kept(&chat, None);
    assert_eq!(read.messages.last().unwrap().id, Id::Stored(first + 69));
    assert_eq!(find(&chat).unwrap().first[0].id, first + 3);
    let group = wait_for(ann.chats.group(&id)).unwrap();
    assert_eq!(group.as_group().unwrap().name(), Some("Us"));
    assert_eq!(texts(&kept(&group, None).messages), [json!([mine.id.stored(), "in the group"])]);
    let refused = wait_for(chat.send("a-nonce-of-its-own-2", "nobody hears it", None));
    assert!(matches!(refused, Err(Trouble::Server(failure)) if failure.is_unreachable()));

    // Turned off, nothing's left of it.
    let files = || fs::read_dir(&ann.folder).unwrap().count();
    let before = files();
    ann.chats.offline().set_on(false).unwrap();
    ann.chats.search().set_on(false).unwrap();
    assert_eq!(files(), before - 2);
    assert!(wait_for(chat.page(None)).is_err() && find(&chat).is_err());
    assert_eq!((ann.chats.offline().size(), ann.chats.search().size()), (0, 0));
    assert_eq!(files(), before - 2);
}

#[test]
fn a_groups_name_is_forgotten_with_the_login() {
    let mut throwaway = Throwaway::start();
    for username in ["ann", "ben", "cat"] {
        throwaway.register(username, PASSWORD);
    }
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let mut cat = throwaway.todays_app("cat", PASSWORD);
    let mut ann = Native::new(&throwaway, "ann");
    ann.befriend(&mut ben);
    ann.befriend(&mut cat);
    ben.does(json!(["befriend", cat.id]));
    cat.does(json!(["befriend", ben.id]));
    let others = vec![ann.person(ben.id), ann.person(cat.id)];
    let id = wait_for(ann.chats.new_group(others, "Us")).unwrap();
    let row = ann.row(&id);
    assert!(ann.look(&id).is_some());
    throwaway.stop();

    // It's known without the server, until they log out.
    ann.start_again();
    let look = |ann: &Native| wait_for(ann.chats.group_look(&row));
    assert_eq!(look(&ann).unwrap().unwrap().0, "Us");
    ann.chats.forget().unwrap();
    ann.start_again();
    assert!(look(&ann).is_err());
}

#[test]
fn searches_a_chat() {
    let throwaway = Throwaway::start();
    throwaway.register("ann", PASSWORD);
    throwaway.register("ben", PASSWORD);
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    let chat = ann.direct(ben.id);
    let mut ids = Vec::new();
    for number in 0..430 {
        let text =
            if number % 100 == 7 { format!("Crêpe {number}") } else { format!("n{number}") };
        ids.push(ben.number(json!(["write", me, text])));
    }
    let find = |words: &str, limit, newest_first, is_more| {
        let wanted = Wanted { words: words.into(), ..Wanted::default() };
        let mut read = 0;
        let hits = chat.search(wanted, limit, newest_first, is_more, |rows| read = rows);
        let hits = wait_for(hits).unwrap();
        (hits.count, hits.first.iter().map(|found| found.id).collect::<Vec<_>>(), read)
    };
    let crepes = [ids[407], ids[307], ids[207], ids[107], ids[7]];
    assert_eq!(find("crepe", 25, true, false), (5, crepes.to_vec(), 430));
    // Only what's new is read, and what's there already isn't asked for.
    assert_eq!(find("CREPE", 2, true, false), (5, crepes[..2].to_vec(), 0));
    assert_eq!(find("crepe", 2, false, true), (5, vec![ids[7], ids[107]], 0));

    // Edited, deleted and new ones elsewhere.
    ben.does(json!(["edit", me, ids[107], "nothing"]));
    ben.does(json!(["delete", ids[7]]));
    let new = ben.number(json!(["write", me, "crêpes!"]));
    let (count, found, read) = find("crepe", 25, true, false);
    assert_eq!((count, found), (4, vec![new, ids[407], ids[307], ids[207]]));
    assert!(read < 430, "{read}");
    assert_eq!(find("nothing", 25, true, false).0, 1);

    // One that's given up is gone on with.
    ann.chats.search().clear().unwrap();
    let wanted = Wanted { words: "crepe".into(), ..Wanted::default() };
    wait_for(async {
        let search = chat.search(wanted, 25, true, false, |_| {});
        assert!(timeout(Duration::from_millis(15), search).await.is_err());
    });
    assert_eq!(find("crepe", 25, true, false).0, 4);

    // Nothing kept: the same is found.
    ann.chats.search().set_on(false).unwrap();
    assert_eq!(find("crepe", 3, true, false), (4, vec![new, ids[407], ids[307]], 430));
    assert_eq!(find("crepe", 3, false, false), (4, vec![ids[207], ids[307], ids[407]], 430));
    assert_eq!(ann.chats.search().size(), 0);
}

fn detail(ann: &Native, group: &str) -> Value {
    wait_for(ann.server.get(format!("group-dms/{group}")).send()).unwrap()
}

fn open(ann: &Native, group: &str, detail: &Value) -> Result<Group> {
    ann.chats.0.open(group, Detail::deserialize(detail).unwrap())
}

#[test]
fn a_server_that_lies() {
    let throwaway = Throwaway::start();
    for username in ["ann", "ben", "eve"] {
        throwaway.register(username, PASSWORD);
    }
    let mut ben = throwaway.todays_app("ben", PASSWORD);
    let mut eve = throwaway.todays_app("eve", PASSWORD);
    let mut ann = Native::new(&throwaway, "ann");
    let me = ann.session.account.id;
    let chat = ann.direct(ben.id);
    let (his, hers) = (ann.person(ben.id), ann.person(eve.id));

    // Eve's keys as Ben's: they're not written to, on this start or the next, until they're accepted.
    let swapped = Person { id: ben.id, ..hers.clone() };
    ann.start_again();
    let refused = wait_for(ann.chats.direct(swapped.clone())).unwrap();
    assert_eq!(refused.err(), Some(Trust::Changed));
    // An encryption key that he hasn't signed.
    let unsigned = Person { encryption_key: hers.encryption_key.clone(), ..his.clone() };
    assert_eq!(wait_for(ann.chats.direct(unsigned.clone())).unwrap().err(), Some(Trust::Broken));
    let contacts = ann.chats.contacts();
    assert!(contacts.accept(&unsigned).is_err());
    let missing = Person { encryption_key_signature: None, ..his.clone() };
    assert_eq!(contacts.check([&his, &missing]).unwrap(), [Trust::Trusted, Trust::Broken]);
    // Compared, and then changed: that's a warning, and accepting it doesn't say it's been compared.
    contacts.set_verified(ben.id, true).unwrap();
    assert_eq!(contacts.check([&his, &swapped]).unwrap(), [Trust::Verified, Trust::Changed]);
    let mine = (me, ann.chats.0.me.public.identity.as_str());
    assert_eq!(contacts.safety_number(mine, ben.id).unwrap().split(' ').count(), 12);
    contacts.accept(&swapped).unwrap();
    assert_eq!(contacts.check([&swapped, &his]).unwrap(), [Trust::Trusted, Trust::Changed]);
    contacts.accept(&his).unwrap();
    assert!(contacts.set_verified(999, true).is_err());

    // Messages that are moved, repeated, or said to be another's.
    let one = ben.number(json!(["write", me, "yes"]));
    let two = ben.number(json!(["write", me, "no"]));
    let rows = |path: String| -> Vec<Value> { wait_for(ann.server.get(path).send()).unwrap() };
    let as_opened = |chat: &Chat, rows: &[Value]| {
        let rows = rows.iter().map(|row| Row::deserialize(row).unwrap()).collect();
        wait_for(chat.open_rows(rows)).unwrap()
    };
    let mut lie = rows(format!("dm-messages/{}", ben.id));
    lie[1]["content"] = lie[0]["content"].clone();
    lie[0]["parent_message_id"] = two.into();
    let mut timeline = Timeline::default();
    timeline.older(as_opened(&chat, &lie), false);
    let [first, copy] = timeline.messages() else { panic!() };
    assert!(first.is_misplaced && !copy.is_misplaced && timeline.is_misplaced(copy));
    lie[0]["sender_id"] = me.into();
    lie[0]["recipient_id"] = ben.id.into();
    assert_eq!(as_opened(&chat, &lie)[0].body, Body::Unreadable);
    assert_eq!(page(&chat)[0].id, Id::Stored(one));

    // A group.
    ann.befriend(&mut eve);
    eve.does(json!(["befriend", ben.id]));
    ben.does(json!(["befriend", eve.id]));
    let id = eve.does(json!(["newGroup", [me, ben.id], "Before"])).as_str().unwrap().to_owned();
    let old = detail(&ann, &id);
    let group = wait_for(ann.chats.group(&id)).unwrap();
    let eves = eve.number(json!(["writeGroup", id, "I'll pay"]));
    let bens = ben.number(json!(["writeGroup", id, "fine"]));
    let mut lie = rows(format!("group-dms/{id}/messages"));
    let honest = as_opened(&group, &lie);
    assert_eq!(texts(&honest), [json!([eves, "I'll pay"]), json!([bens, "fine"])]);
    lie[1]["content"] = lie[0]["content"].clone();
    lie[0]["parent_message_id"] = bens.into();
    let read = as_opened(&group, &lie);
    // Hers as his doesn't open, and hers as an answer isn't what she signed.
    assert_eq!((&read[0].body, &read[1].body), (&Body::Forged, &Body::Unreadable));

    // A poll's end shows its author's poll, with the votes that are signed.
    let poll = |from: &Value, content: &str| {
        let mut end = from.clone();
        end["system"] = "poll_end".into();
        end["content"] = "".into();
        end["parent_message_id"] = from["id"].clone();
        end["parent_content"] = content.into();
        end["parent_epoch"] = from["epoch"].clone();
        end["parent_sender_id"] = from["sender_id"].clone();
        as_opened(&group, &[end]).remove(0).body
    };
    let honest = rows(format!("group-dms/{id}/messages"));
    let theirs = honest[0]["content"].as_str().unwrap();
    let ended = Body::PollEnded { poll: Some("I'll pay".into()), sent_at: None, votes: Vec::new() };
    assert_eq!(poll(&honest[0], theirs), ended);
    let ended = Body::PollEnded { poll: None, sent_at: None, votes: Vec::new() };
    assert_eq!(poll(&honest[1], theirs), ended);

    // Taking back that somebody was taken out, or anything else that was there.
    eve.does(json!(["rename", id, "After"]));
    eve.does(json!(["remove", id, ben.id]));
    let new = detail(&ann, &id);
    let opened = open(&ann, &id, &new).unwrap();
    assert_eq!(opened.name(), Some("After"));
    assert!(matches!(open(&ann, &id, &old), Err(Trouble::OldLog)));
    ann.start_again();
    assert!(matches!(open(&ann, &id, &old), Err(Trouble::OldLog)));
    // The older name's left alone, and a plain one never read.
    let mut lie = new.clone();
    for field in ["name_ciphertext", "name_epoch", "name_version"] {
        lie[field] = old[field].clone();
    }
    assert_eq!(open(&ann, &id, &lie).unwrap().name(), Some("After"));
    lie["name_version"] = Value::Null;
    lie["name"] = "Something else".into();
    assert_eq!(open(&ann, &id, &lie).unwrap().name(), Some("After"));

    // An entry of the server's own, one changed, one left out.
    let mut lie = new.clone();
    let mut extra = lie["log"][1].clone();
    extra["seq"] = lie["log"].as_array().unwrap().len().into();
    lie["log"].as_array_mut().unwrap().push(extra);
    assert!(matches!(open(&ann, &id, &lie), Err(Trouble::BadLog)));
    let mut lie = new.clone();
    lie["log"].as_array_mut().unwrap().remove(1);
    assert!(matches!(open(&ann, &id, &lie), Err(Trouble::BadLog)));

    // Another key for somebody in it: nothing's sent, and nobody's asked to accept what can't be.
    let mut lie = new.clone();
    for user in lie["users"].as_array_mut().unwrap() {
        if user["id"] == eve.id {
            user["identity_key"] = his.identity_key.clone().into();
            user["encryption_key"] = his.encryption_key.clone().into();
            user["encryption_key_signature"] = his.encryption_key_signature.clone().into();
        }
    }
    let opened = open(&ann, &id, &lie).unwrap();
    let [problem] = &opened.problems[..] else { panic!() };
    assert_eq!((problem.person, problem.can_accept), (eve.id, false));
    assert!(opened.epoch_now().is_none());
    let asked = wait_for(ann.chats.epoch_now(Arc::new(opened)));
    assert!(matches!(asked, Err(Trouble::CantSend(names)) if names == ["eve"]));

    // A key said to be from another time, or by somebody else.
    for (field, value) in [("log_seq", json!(1)), ("creator_id", json!(me))] {
        let mut lie = new.clone();
        for epoch in lie["epochs"].as_array_mut().unwrap() {
            epoch[field] = value.clone();
        }
        assert!(open(&ann, &id, &lie).unwrap().epoch_now().is_none(), "{field}");
    }

    // What's kept is sealed.
    for file in fs::read_dir(&ann.folder).unwrap() {
        let bytes = fs::read(file.unwrap().path()).unwrap();
        let has = |text: &str| bytes.windows(text.len()).any(|part| part == text.as_bytes());
        assert!(!has("After") && !has(his.identity_key.as_deref().unwrap()));
    }
}

#[test]
fn files_go_with_a_message() {
    let throwaway = Throwaway::start();
    for name in ["ann", "ben"] {
        throwaway.register(name, PASSWORD);
    }
    let (ann, mut ben) = (Native::new(&throwaway, "ann"), throwaway.todays_app("ben", PASSWORD));
    let me = ann.session.account.id;
    ann.befriend(&mut ben);
    let chat = ann.direct(ben.id);

    let path = ann.folder.join("a [b].txt");
    let write = || fs::write(&path, "some text").unwrap();
    write();
    let changed = path.metadata().unwrap().modified().unwrap();
    let (text, looking) =
        Attached::new("a [b].txt", "text/plain", Source::file(path.clone()).unwrap());
    // Nobody finds out anything about it.
    drop(looking);
    let (mut picture, looking) = Attached::new("p.png", "image/png", Source::memory(*b"a picture"));
    picture.is_spoiler = true;
    let files = [text.clone(), picture.clone()];
    let typed = format!(
        r"see ![a \[b\].txt](attachment:{}) ![p.png](attachment:{})",
        text.number, picture.number
    );

    // They stay with what's typed, and only there.
    chat.keep_typed(&typed);
    assert!(!chat.typed().contains("attachment:"));
    chat.keep_files(files.to_vec());
    assert_eq!((ann.direct(ben.id).typed(), chat.files()), (typed.clone(), files.to_vec()));
    assert!(ann.chats.notes().unwrap().files().is_empty());
    chat.keep_files(Vec::new());

    // The first file's gone when it's sent: the message stays, with both.
    fs::remove_file(&path).unwrap();
    let (one, shown) = chat.outgoing(&typed, &files, None, 0);
    assert_eq!((&*shown.files, shown.body.text().map(|it| &**it)), (&files[..], Some(&*typed)));
    let mut told = chat.uploaded_changes();
    assert_eq!(chat.uploaded(), None);
    let sent = wait_for(chat.send_or_keep(one));
    assert!(matches!(sent, Err(Trouble::NotUploaded(None))), "{sent:?}");
    assert!(told.has_changed().unwrap() && chat.uploaded().is_none());
    told.mark_unchanged();
    let unsent = chat.unsent(&[]);
    let Id::Unsent(nonce) = &unsent[0].id else { panic!() };
    assert_eq!(*unsent[0].files, files);

    // It's back, and it's sent once more, with what was found out about the other meanwhile.
    write();
    fs::File::options().write(true).open(&path).unwrap().set_modified(changed).unwrap();
    let small = Some(b"small"[..].into());
    looking.found(Known { shape: Some((30, 20)), small, ..Known::default() });
    let (one, _) = chat.take_unsent(nonce).unwrap();
    let kept = one.clone();
    let message = wait_for(chat.send_or_keep(one)).unwrap();
    assert!(message.files.is_empty() && chat.uploaded().is_none());
    let said = message.body.text().unwrap();
    let there = kept.uploaded();
    let [(_, first), (_, second)] = &there[..] else { panic!() };
    assert_eq!(**said, format!(r"see ![a \[b\].txt]({first}) ![p.png]({second})"));
    assert_eq!(ben.texts(&json!(me)), [json!([message.id.stored(), &**said])]);
    let read = ben.does(json!(["file", &**second]));
    assert_eq!(
        (&read["size"], &read["width"], &read["height"]),
        (&json!(9), &json!(30), &json!(20))
    );
    assert!(second.ends_with("&sp=1") && !first.contains("&sp="));

    // Nothing's uploaded twice; and if only the answer was lost, it's known to have arrived.
    wait_for(chat.upload(kept.uploads())).unwrap();
    assert_eq!(kept.uploaded(), there);
    ann.chats.0.unsent.keep(&chat.id(), kept);
    assert_eq!(chat.unsent(&[]).len(), 1);
    assert!(chat.unsent(&[Arc::new(message)]).is_empty());
}
