//! A chat's messages, for compare/messages.mjs to put beside today's: messages [theme]
//! [compact] [how many] [replies] [notices] [forwards] [polls] [votes] [previews] [held] [moving] [attachments] [voices] [videos] [gifs] [gates]
//! [youtube] [bare] [new=an id]

// What messages.mjs reads.
#![allow(clippy::print_stdout)]

use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, ImageSource, KeyDownEvent, Render, Window,
    WindowOptions, canvas, div, prelude::*, px,
};
use serde_json::{Value, json};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    known::Known,
    look::{self, Looks},
    messages::{Event, MessageList},
    named::Named,
    pictures, selecting,
    ui::colour,
};
use voicaw_client::{
    attachment::{Address, Stored},
    chat::{Change, Display, Message, PAGE, Timeline},
    editor::Names,
    theme::{Colour, Theme},
};

struct Someone;

impl Names for Someone {
    fn person(&self, id: &str) -> Option<String> {
        match id {
            "1" => Some("Me".into()),
            "2" => Some("bob".into()),
            "7" => Some("Ann Smith".into()),
            _ => None,
        }
    }
    fn role(&self, _: &str) -> Option<(String, Option<Colour>)> {
        None
    }
    fn channel(&self, _: &str) -> Option<String> {
        None
    }
}

impl Known for Someone {
    fn is_me(&self, id: &str) -> bool {
        id == "1"
    }
    fn other(&self) -> Option<i64> {
        Some(7)
    }
    fn username(&self, id: &str) -> Option<String> {
        (id == "7").then(|| "ann".into())
    }
    fn shade(&self, id: &str) -> Option<Colour> {
        (id == "7").then_some(Colour(0xe67e_22ff))
    }
    fn store(&self) -> Option<String> {
        Some(std::env::var("STORE").unwrap_or_else(|_| "https://s3".into()))
    }
    fn emoji(&self, _: &str, _: gpui::Pixels) -> ImageSource {
        icon::BELL.into()
    }
}

/// The list, and older ones that are given when it asks for them.
struct Shown {
    list: Entity<MessageList>,
    timeline: Timeline,
    older: Vec<Arc<Message>>,
    focus: FocusHandle,
    is_many: bool,
}

impl Shown {
    fn told(&mut self, list: &Entity<MessageList>, event: &Event, cx: &mut Context<Self>) {
        match event {
            Event::Pressed(_, target) => println!("pressed {target:?}"),
            Event::NearsEnd => {}
            Event::NearsStart => {
                println!("asked");
                let list = list.clone();
                // As if from far away.
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(120)).await;
                    let _ = this.update(cx, |this, cx| {
                        let page = this.older.split_off(this.older.len().saturating_sub(PAGE));
                        let page = page.into_iter().map(Arc::unwrap_or_clone).collect();
                        this.timeline.older(page, !this.older.is_empty());
                        list.update(cx, |list, cx| list.set(&this.timeline, &[], &[], None, cx));
                    });
                })
                .detach();
            }
        }
    }

    /// Alt and n: a new one comes. d: the newest is deleted. j: to one further up.
    fn key(&mut self, key: &str, cx: &mut Context<Self>) {
        let last = self.timeline.messages().last().cloned().expect("there are some");
        let id = last.id.stored().expect("it's stored");
        match key {
            "n" => {
                let new = json!({ "by": 7, "name": "ann", "at": last.at + 5, "text": "A new one" });
                self.timeline.apply(Change::New(Box::new(message(id as usize + 1, &new))));
            }
            // To one far up.
            "j" => {
                self.list.update(cx, |list, cx| list.show(id - 30, cx));
                return;
            }
            "d" => {
                self.timeline.apply(Change::Deleted(id));
            }
            _ => return,
        }
        self.list.update(cx, |list, cx| list.set(&self.timeline, &[], &[], None, cx));
    }
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // How long each frame took to make, for a check to read.
        let started = std::env::var("FRAMES").is_ok().then(Instant::now);
        let ended = canvas(
            |_, _, _| {},
            move |_, (), _, _| {
                if let Some(started) = started {
                    println!("frame {}", started.elapsed().as_micros());
                }
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .bg(colour(cx.colours().bg_subtle))
            .font_family(FONT)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !selecting::key(event, window, cx) && event.keystroke.modifiers.alt {
                    this.key(&event.keystroke.key, cx);
                }
            }))
            // Something above it, for the mouse to be past its edge.
            .when(self.is_many, |it| it.pt(px(40.)))
            .child(div().named("list").size_full().child(self.list.clone()))
            .child(ended.absolute())
    }
}

fn message(id: usize, of: &Value) -> Message {
    let is = |what: &str| of[what] == true;
    let body = match of {
        _ if is("forged") => json!("Forged"),
        _ if of["call"].is_object() => json!({ "Call": of["call"].to_string() }),
        _ if of["pinned_it"].is_i64() => json!("Pinned"),
        _ if of["ended"].is_string() => {
            let votes = &of["votes"];
            json!({ "PollEnded": { "poll": of["ended"], "sent_at": 1_766_563_000, "votes": votes } })
        }
        _ if !of["log"].is_null() => json!({ "Members": of["log"] }),
        _ => json!({ "Text": of["text"] }),
    };
    let reacted = of["reactions"].as_array().into_iter().flatten().enumerate();
    let reacted = reacted.map(|(n, one)| json!({ "id": n, "by": one[0], "emoji": one[1] }));
    let reacted: Vec<_> = reacted.collect();
    let embeds = of["embeds"].as_array().into_iter().flatten().map(|one| {
        let kind = if one["type"] == "article" { "Article" } else { "Link" };
        json!({
            "kind": kind, "url": one["url"], "title": one["title"], "description": one["description"],
            "colour": one["color"], "site": one["provider"]["name"], "image": one["image"],
            "thumbnail": one["thumbnail"], "video": one["video"],
        })
    });
    let embeds: Vec<_> = embeds.collect();
    let id = match of["status"].as_str() {
        Some("pending") => json!({ "Sending": format!("n{id}") }),
        Some("failed") => json!({ "Unsent": format!("n{id}") }),
        _ => json!({ "Stored": id }),
    };
    let message = json!({
        "id": id, "by": of["by"], "by_name": of["name"], "at": of["at"], "body": body,
        "is_edited": is("edited"), "pin": is("pinned").then(|| json!({ "at": 1 })), "reactions": reacted,
        "embeds": embeds, "is_misplaced": is("misplaced"), "is_unsigned": is("unsigned"),
        "parent": of["parent"],
    });
    serde_json::from_value(message).expect("a message")
}

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    if given.first().is_some_and(|first| first == voicaw_web::ARGUMENT) {
        // As a computer without a web view does: what's pressed opens in the browser. `chat` has a player.
        let why = voicaw_web::News::Unavailable("none in this example".into());
        voicaw_helper::say(&mut std::io::stdout().lock(), &why, &[]).expect("the app hears it");
        return;
    }
    let is_given = |name: &str| given.iter().any(|one| one == name);
    let theme = Theme::ALL.into_iter().find(|theme| is_given(theme.name())).unwrap_or_default();
    let display = if is_given("compact") { Display::Compact } else { Display::Cozy };
    let (is_replies, is_held) = (is_given("replies"), is_given("held") || is_given("gates"));
    let (is_youtube, is_bare) = (is_given("youtube"), is_given("bare"));
    let file = match () {
        () if is_replies => include_str!("replies.json"),
        () if is_given("notices") => include_str!("notices.json"),
        () if is_given("forwards") => include_str!("forwards.json"),
        () if is_given("polls") => include_str!("polls.json"),
        () if is_given("previews") || is_given("held") => include_str!("previews.json"),
        () if is_given("moving") => include_str!("moving.json"),
        () if is_given("videos") => include_str!("videos.json"),
        () if is_given("voices") => include_str!("voices.json"),
        () if is_given("attachments") => include_str!("attachments.json"),
        () if is_given("gifs") || is_given("gates") => include_str!("gifs.json"),
        () if is_given("unsent") => include_str!("unsent.json"),
        () if is_given("votes") => include_str!("votes.json"),
        () => include_str!("messages.json"),
    };
    // Or a file of the script's own.
    let own = std::env::var("MESSAGES").ok().and_then(|path| std::fs::read_to_string(path).ok());
    let mut file: Vec<Value> =
        serde_json::from_str(own.as_deref().unwrap_or(file)).expect("the messages");
    // Some are of a while before now, as the script has it.
    let now: i64 = std::env::var("NOW").ok().and_then(|now| now.parse().ok()).unwrap_or_default();
    for of in &mut file {
        if let Some(ago) = of["ago"].as_i64() {
            of["at"] = json!(now - ago);
        }
    }
    let all = file.clone();
    for of in &mut file {
        if of["ended"].is_string() || of["pinned_it"].is_i64() {
            of["parent"] = json!({ "id": 1 });
        }
        let Some(id) = of["answers"].as_i64() else { continue };
        let answered = usize::try_from(id - 1).ok().and_then(|at| all.get(at));
        let is_result = of["result"] == true;
        of["parent"] = json!({
            "id": id, "by": answered.map(|one| &one["by"]), "by_name": answered.map(|one| &one["name"]),
            "body": answered.filter(|_| !is_result).map(|one| json!({ "Text": one["text"] })),
            "system": is_result.then_some("poll_end"),
        });
    }
    let new_from = given.iter().find_map(|one| one.strip_prefix("new=")?.parse().ok());
    // As many as are asked for, from the same ones.
    let many = given.iter().find_map(|one| one.parse().ok()).unwrap_or(file.len());
    let texts = file.iter().filter_map(|of| of["text"].as_str());
    let addresses = texts
        .flat_map(|text| text.split("](").skip(1))
        .filter_map(|rest| Address::read(rest.split(')').next().unwrap_or_default()).map(Arc::new));
    let stored: Vec<_> =
        addresses.flat_map(|of| [Stored::File(of.clone()), Stored::Small(of)]).collect();
    let messages = (0..many).map(|n| {
        let round = many.div_ceil(file.len()) - 1 - n / file.len();
        let mut of = file[n % file.len()].clone();
        of["at"] = json!(of["at"].as_i64().expect("a time") - 200_000 * round as i64);
        if many > file.len() {
            of["text"] = json!(format!("{n}: {}", of["text"].as_str().unwrap_or("-")));
        }
        message(n + 1, &of)
    });
    let mut messages: Vec<_> = messages.collect();
    let is_many = many > file.len();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        look::start_with(theme, cx);
        cx.change_settings(|settings| {
            settings.messages = display;
            settings.privacy.link_previews = !is_bare;
            settings.privacy.youtube = is_youtube;
            settings.privacy.link_pictures = !is_held;
            settings.privacy.gifs = !is_held;
        });
        // Nothing here is fetched.
        for file in std::env::var("PICTURES")
            .ok()
            .and_then(|it| std::fs::read_dir(it).ok())
            .into_iter()
            .flatten()
        {
            let file = file.expect("a file").path();
            let name = file.file_name().expect("its name").to_string_lossy().into_owned();
            let site = if name == "hqdefault.jpg" {
                "i.ytimg.com/vi/dQw4w9WgXcQ"
            } else {
                "pictures.test"
            };
            let bytes = std::fs::read(&file).expect("it's read");
            // The server's, whichever message has it, and as that has it.
            for stored in &stored {
                let url = match stored {
                    Stored::File(of) => Some(&of.url),
                    Stored::Small(of) => of.poster.as_ref(),
                    Stored::Plain(url) => Some(url),
                };
                if url.is_some_and(|url| url.ends_with(&format!("/{name}"))) {
                    pictures::keep(&pictures::Source::Stored(stored.clone()), bytes.clone(), cx);
                }
            }
            let address = format!("https://{site}/{name}");
            pictures::keep(&pictures::Source::Gif(address.clone()), bytes.clone(), cx);
            pictures::keep(&pictures::Source::Site(address), bytes, cx);
        }
        let bounds = Bounds::centered(None, gpui::size(px(620.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Voicaw".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let shown = move |window: &mut Window, cx: &mut App| {
            cx.new(|cx: &mut Context<Shown>| {
                let list = cx.new(|cx| MessageList::new(Rc::new(Someone), cx));
                cx.subscribe(&list, |this, list, event, cx| this.told(&list, event, cx)).detach();
                let mut timeline = Timeline::default();
                let page = messages.split_off(messages.len().saturating_sub(PAGE));
                timeline.older(page, !messages.is_empty());
                list.update(cx, |list, cx| list.set(&timeline, &[], &[], new_from, cx));
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                let older = messages.into_iter().map(Arc::new).collect();
                Shown { list, timeline, older, focus, is_many }
            })
        };
        cx.open_window(options, shown).detach();
    });
}
