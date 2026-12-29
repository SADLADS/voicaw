//! A chat with somebody on a server, for compare/chat.mjs: chat <server> <the same, that may be out of reach> <username>
//! <password> <id> <folder>. Says what's in it whenever that changes.

// What chat.mjs reads.
#![allow(clippy::print_stdout)]

use std::{path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, ImageSource, KeyDownEvent, Render, Window,
    WindowOptions, div, prelude::*, px,
};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    known::Known,
    look::{self, Looks},
    messages::{OpenChat, Told},
    named::Named,
    ui::colour,
};
use voicaw_client::{
    account::{LogIn, log_in},
    chat::{Chat, Chats},
    device::{Device, Keyring},
    editor::Names,
    server::{Live, News, Place, Presence, Server},
    theme::Colour,
};

struct Someone;

impl Names for Someone {
    fn person(&self, _: &str) -> Option<String> {
        None
    }
    fn role(&self, _: &str) -> Option<(String, Option<Colour>)> {
        None
    }
    fn channel(&self, _: &str) -> Option<String> {
        None
    }
}

impl Known for Someone {
    fn emoji(&self, _: &str) -> ImageSource {
        icon::BELL.into()
    }
}

/// With how many were written.
struct Shown(Entity<OpenChat>, FocusHandle, usize);

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.1)
            // The next one is written.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "f2" {
                    this.2 += 1;
                    let text = format!("mine {}", this.2);
                    this.0.update(cx, |chat, cx| chat.send(&text, None, cx));
                }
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
async fn open(given: &[String]) -> (Server, Chat) {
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
    (server, chat.unwrap_or_else(|_| panic!("their key")))
}

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        look::start(voicaw_client::settings::Keeping::nowhere(), cx);
        cx.spawn(async move |cx| {
            let (server, chat) = open(&given).await;
            let (live, mut news) = Live::start(&server, Presence::default());
            let chat = cx.update(|cx| {
                let empty = |cx: &App| cx.t("chat.pane.empty");
                let chat = cx.new(|cx| OpenChat::new(chat, Rc::new(Someone), empty, cx));
                cx.subscribe(&chat, |_, told, _| match told {
                    Told::Read => println!("read"),
                    Told::NotFound => println!("not found"),
                    Told::NotSent(_) => println!("not sent"),
                    Told::Pressed(..) => (),
                })
                .detach();
                cx.observe(&chat, |chat, cx| {
                    let chat = chat.read(cx);
                    let texts = chat.timeline().messages().iter();
                    let texts: Vec<_> = texts.filter_map(|one| one.body.text()).collect();
                    let unsent = chat.unsent().iter().filter_map(|one| one.body.text());
                    let unsent: Vec<_> = unsent.collect();
                    let (kept, more) = (chat.is_kept(), chat.timeline().has_more);
                    println!("shown {}", serde_json::json!([kept, more, texts, unsent]));
                })
                .detach();
                chat
            });
            let shown = chat.clone();
            let window = cx.update(|cx| {
                cx.open_window(
                    WindowOptions {
                        window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::centered(
                            None,
                            gpui::size(px(620.), px(600.)),
                            cx,
                        ))),
                        titlebar: Some(gpui::TitlebarOptions {
                            title: Some("Voicaw".into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |window, cx| {
                        cx.new(|cx| {
                            let focus = cx.focus_handle();
                            focus.focus(window, cx);
                            Shown(shown, focus, 0)
                        })
                    },
                )
            });
            window.await.expect("a window");
            while let Some(news) = news.recv().await {
                let news: Rc<News> = Rc::new(news);
                chat.read_with(cx, |chat, _| chat.told(&news));
            }
            drop(live);
        })
        .detach();
    });
}
