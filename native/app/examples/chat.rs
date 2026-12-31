//! A chat with somebody on a server, for compare/chat.mjs: chat <server> <the same, that may be out of reach> <username>
//! <password> <id> <folder>. Says what's in it whenever that changes.

// What chat.mjs reads.
#![allow(clippy::print_stdout)]

use std::{path::PathBuf, process::ExitCode, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable, Image, ImageFormat,
    ImageSource, KeyDownEvent, Render, SharedString, Window, WindowOptions, div, prelude::*, px,
};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    chat_pane::ChatPane,
    forward::{Picture, Place as To, forward},
    frame::{Frame, Page},
    known::Known,
    look::{self, Looks},
    message_box::Around,
    messages::{OpenChat, Told},
    named::Named,
    pictures,
    spelling::Spelling,
    ui::colour,
};
use voicaw_client::pages::Route;
use voicaw_client::{
    account::{LogIn, log_in},
    chat::{Chat, Chats, Onward},
    device::{Device, Keyring},
    editor::Names,
    emoji::Used,
    gifs::Gifs,
    server::{Live, News, Place, Presence, Server},
    spelling::{Language, OwnWords},
    suggestions::{Mentionable, Person},
    theme::{Colour, Theme},
};

/// Ann, who it is, and ben, by their ids.
struct Someone(i64, i64, Option<Used>, Option<Gifs>);

impl Names for Someone {
    fn person(&self, id: &str) -> Option<String> {
        let who = [(self.0, "ann"), (self.1, "ben")];
        Some(who.iter().find(|(one, _)| one.to_string() == id)?.1.to_owned())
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
        id == self.0.to_string()
    }
    fn used(&self) -> Option<&Used> {
        self.2.as_ref()
    }
    fn gifs(&self) -> Option<&Gifs> {
        self.3.as_ref()
    }
    fn mentionable(&self) -> Mentionable {
        // One of them is called something else.
        let person = |id, name: &str, username: &str| Person {
            id,
            name: name.to_owned(),
            username: username.to_owned(),
        };
        let people = vec![person(self.1, "Timothy", "ben"), person(self.0, "ann", "ann")];
        Mentionable { people, ..Mentionable::default() }
    }
    fn store(&self) -> Option<String> {
        std::env::var("STORE").ok()
    }
    fn largest_upload(&self) -> u64 {
        let given = std::env::var("LARGEST").ok().and_then(|it| it.parse().ok());
        given.unwrap_or(500 * 1024 * 1024)
    }
    fn emoji(&self, _: &str, _: gpui::Pixels) -> ImageSource {
        icon::BELL.into()
    }
}

impl Around for Someone {
    fn label(&self) -> SharedString {
        "Message ben".into()
    }
}

/// The GIFs of a server that has some, with their pictures here already.
struct Theirs(Gifs);

impl gpui::Global for Theirs {}

fn start_gifs(server: &Server, cx: &mut App) {
    cx.change_settings(|it| it.privacy.link_previews = std::env::var("NO_PREVIEWS").is_err());
    cx.change_settings(|it| it.privacy.youtube = std::env::var("NO_YOUTUBE").is_err());
    let Ok(at) = std::env::var("GIFS") else { return };
    let server = Server::new(place(&at), server.login()).expect("certificates");
    cx.set_global(Theirs(Gifs::new(&server)));
    let folder = std::env::var("GIF_FILES").expect("a folder");
    for file in std::fs::read_dir(folder).expect("a folder").flatten() {
        let name = file.file_name().into_string().expect("a name");
        let bytes = std::fs::read(file.path()).expect("one");
        let of = pictures::Source::Gif(format!("https://static.klipy.com/{name}"));
        pictures::keep(&of, bytes, cx);
    }
    cx.change_settings(|settings| settings.privacy.gifs = std::env::var("ASKS").is_err());
}

struct Shown(Entity<ChatPane>, Used);

impl Focusable for Shown {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.0.read(cx).composer().focus_handle(cx)
    }
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            // The last one's answered, and something goes wrong.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                // It's left and opened again.
                if key == "f6" {
                    let chat = this.0.read(cx).messages().read(cx).chat().clone();
                    this.0 = pane(chat, this.1.clone(), window, cx);
                    return cx.notify();
                }
                // A picture's copied somewhere.
                if key == "f7" {
                    let file = std::fs::read(std::env::var("COPIED").expect("one")).expect("one");
                    let image = Image::from_bytes(ImageFormat::Png, file);
                    return cx.write_to_clipboard(ClipboardItem::new_image(&image));
                }
                if key == "f5" {
                    let chat = this.0.read(cx).messages().read(cx).chat().clone();
                    let what = Onward { at: Some(1), text: "What it said, and **more**".into() };
                    return chat.chats().set_onward(&chat.id(), Some(what));
                }
                this.0.update(cx, |pane, cx| {
                    let last = pane.messages().read(cx).timeline().messages().last().cloned();
                    pane.composer().update(cx, |it, cx| match key {
                        "f3" => it.reply_to(last.expect("there's one"), window, cx),
                        "f4" => it.say(Some(cx.t("chat.pane.jumpFailed")), cx),
                        _ => (),
                    });
                });
            }))
            .bg(colour(cx.colours().bg_subtle))
            .text_color(colour(cx.colours().fg))
            .font_family(FONT)
            .child(div().named("list").size_full().child(self.0.clone()))
    }
}

fn place(at: &str) -> Place {
    Place::new(&format!("{at}/api/"), &format!("{}/", at.replace("http", "ws"))).expect("a place")
}

/// The chat, once it's there: the first time that takes the server.
async fn open(given: &[String]) -> (Server, Used, OwnWords, Chat) {
    let [server, between, username, password, id, folder] = given else { panic!("six are needed") };
    let server = Server::new(place(server), None).expect("certificates");
    let LogIn::Done(session) = log_in(&server, username, password).await.expect("a login") else {
        panic!("it asks for a code");
    };
    #[cfg(target_os = "linux")]
    let keyring = Keyring::None;
    #[cfg(windows)]
    let keyring = Keyring;
    let device = Device::open(&PathBuf::from(folder), &keyring).expect("a device");
    let device = Arc::new(device);
    server.set_login(Some(session.login.clone()));
    let id: i64 = id.parse().expect("an id");
    let people = Chats::new(&server, &session, &device, (false, false)).expect("chats");
    let people = people.people().await.expect("people");
    let person = people.into_iter().find(|person| person.id == id).expect("them");

    let server = Server::new(place(between), Some(session.login.clone())).expect("certificates");
    let chats = Chats::new(&server, &session, &device, (true, true)).expect("chats");
    let chat = chats.direct(person).await.expect("a chat");
    let used = Used::new(&server, &session).expect("keys");
    let words = OwnWords::new(&server, &session).expect("keys");
    (server, used, words, chat.unwrap_or_else(|_| panic!("their key")))
}

fn pane(chat: Chat, used: Used, window: &mut Window, cx: &mut App) -> Entity<ChatPane> {
    let empty = |cx: &App| cx.t("chat.pane.empty");
    let pane = cx.new(|cx| {
        let around = Rc::new(Someone(
            chat.me(),
            ben(),
            Some(used),
            cx.try_global::<Theirs>().map(|it| it.0.clone()),
        ));
        let pane = ChatPane::new(chat, around, "ben".into(), empty, 5000, window, cx);
        cx.subscribe(pane.messages(), told).detach();
        cx.observe(pane.messages(), say).detach();
        pane
    });
    window
        .subscribe(&pane, cx, |pane, told: &Told, window, cx| {
            let Told::Forward(what) = told else { return };
            let (known, chat) =
                (Someone(0, 0, None, None), pane.read(cx).messages().read(cx).chat().clone());
            let to = move |to: &Route, what: Onward, _: &mut Window, _: &mut App| {
                let to = match to {
                    Route::Direct(id) => id.to_string(),
                    Route::Group(id) => format!("group-{id}"),
                    Route::Guild { channel, .. } => format!("channel-{}", channel.unwrap_or(0)),
                    _ => "notes".to_owned(),
                };
                println!("on to {to}");
                chat.chats().set_onward(&to, Some(what));
            };
            forward(what.clone(), true, &known, |_| places(), to, window, cx);
        })
        .detach();
    pane
}

fn ben() -> i64 {
    std::env::args().nth(5).and_then(|id| id.parse().ok()).expect("an id")
}

fn places() -> Vec<To> {
    let place = |route: Route, name: &str, username: Option<&str>, guild: Option<&str>, picture| {
        let (username, guild) = (username.map(Into::into), guild.map(|it| it.to_owned().into()));
        To { route, name: name.to_owned().into(), username, guild, picture }
    };
    let ben = ben();
    vec![
        place(Route::Notes, "Notes", None, None, Picture::Notes),
        place(Route::Direct(ben), "ben", Some("ben"), None, Picture::Person(ben, None)),
        place(Route::Group("1".into()), "Some friends", None, None, Picture::Group(None, 3)),
        place(
            Route::guild(1, Some(1)),
            "general",
            None,
            Some("The Shed"),
            Picture::Channel(icon::HASHTAG),
        ),
    ]
}

fn told(_: &mut ChatPane, _: Entity<OpenChat>, told: &Told, _: &mut Context<ChatPane>) {
    match told {
        Told::Read => println!("read"),
        Told::NotFound => println!("not found"),
        Told::NotSent(_) => println!("not sent"),
        Told::Sending
        | Told::NotTimed
        | Told::PinsChanged
        | Told::Form(_)
        | Told::Pressed(..)
        | Told::Forward(_)
        | Told::Report(_)
        | Told::Thread(_) => {}
    }
}

fn say(_: &mut ChatPane, chat: Entity<OpenChat>, cx: &mut Context<ChatPane>) {
    let chat = chat.read(cx);
    let texts = chat.timeline().messages().iter();
    let texts: Vec<_> = texts.filter_map(|one| one.body.text()).collect();
    let unsent = chat.unsent().iter().filter_map(|one| one.body.text());
    let unsent: Vec<_> = unsent.collect();
    let (kept, more) = (chat.is_kept(), chat.timeline().has_more);
    println!("shown {}", serde_json::json!([kept, more, texts, unsent]));
}

fn main() -> ExitCode {
    let given: Vec<String> = std::env::args().skip(1).collect();
    if given.first().is_some_and(|first| first == voicaw_pdf::ARGUMENT) {
        return voicaw_pdf::serve();
    }
    if given.first().is_some_and(|first| first == voicaw_web::ARGUMENT) {
        return voicaw_web::serve();
    }
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        let theme = std::env::var("THEME").ok();
        let theme = Theme::ALL.into_iter().find(|one| Some(one.name()) == theme.as_deref());
        look::start_with(theme.unwrap_or_default(), cx);
        cx.set_reduce_motion(std::env::var("STILL").is_ok_and(|still| !still.is_empty()));
        cx.spawn(async move |cx| {
            let (server, used, words, chat) = open(&given).await;
            let (live, mut news) = Live::start(&server, Presence::default());
            let (tell, told) = futures::channel::oneshot::channel();
            let window = cx.update(|cx| {
                start_gifs(&server, cx);
                let taught = Some(words.clone());
                Spelling::shared(cx).update(cx, |it, cx| it.set_words(taught, cx));
                if std::env::var("SPELLING").is_ok() {
                    cx.change_settings(|it| it.spelling.language = Some(Language::British));
                }
                let options = WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::centered(
                        None,
                        gpui::size(px(620.), px(632.)),
                        cx,
                    ))),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("Voicaw".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                cx.open_window(options, |window, cx| {
                    let pane = pane(chat, used.clone(), window, cx);
                    let shown = cx.new(|_| Shown(pane, used));
                    let _ = tell.send(shown.clone());
                    cx.new(|cx| Frame::new(Page::new(shown), window, cx))
                })
            });
            window.await.expect("a window");
            let shown = told.await.expect("what it shows");
            while let Some(news) = news.recv().await {
                let news: Rc<News> = Rc::new(news);
                shown.update(cx, |shown, cx| {
                    shown.1.hear(&news);
                    words.hear(&news);
                    shown.0.update(cx, |pane, cx| pane.told(&news, cx));
                });
            }
            drop(live);
        })
        .detach();
    });
    ExitCode::SUCCESS
}
