//! The pieces the window's made of, in the window's own frame, for compare/pieces.mjs to use and photograph:
//! pieces [theme] [a server's address and port, to show errors instead, or `layout` or `form` for those] [still, for a picture]

// What pieces.mjs reads.
#![allow(clippy::print_stdout)]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, Render, ScrollHandle, Window, WindowOptions, div, point, prelude::*, px, size,
};
use voicaw_app::{
    assets::{self, Assets, icon},
    button::{self, Button, Kind},
    connection::{Connection, Strip},
    dialog::{self, Question},
    failed::Failed,
    form,
    frame::{Frame, Page},
    layout::{Layout, List, Shown},
    look::{self, Looks},
    menu::{self, Entry, Item},
    message_box::{BoxEvent, MessageBox},
    named::Named,
    pages::{self, Pages},
    scroll::{Bar, scrolls},
    toast,
    ui::{colour, tip},
};
use voicaw_client::{
    editor::Field,
    pages::Route,
    problem::Problem,
    server::{Live, Login, Place, Presence, Server},
    theme::Theme,
};

struct Pieces {
    focus: FocusHandle,
}

fn says(what: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    move |_, _| println!("picked {what}")
}

fn entries() -> Vec<Entry> {
    let mute =
        [("For 15 minutes", false), ("For 1 hour", true), ("Until I turn it back on", false)];
    let mute = mute
        .map(|(label, is_chosen)| Item::new(label).chosen(is_chosen).on_pick(says(label)).into());
    vec![
        Item::new("Mark as read").icon(icon::CHECK).on_pick(says("read")).into(),
        Item::new("Mute").hint("Until 18:00").submenu(mute).into(),
        Item::new("Can't be picked")
            .icon(icon::BELL)
            .disabled(true)
            .on_pick(says("disabled"))
            .into(),
        Entry::Line,
        Item::new("Fails after a while")
            .on_pick_waiting(|_, _, cx| {
                let timer = cx.background_executor().timer(Duration::from_millis(300));
                cx.spawn(async move |_| {
                    timer.await;
                    Err("Something went wrong. 😿".into())
                })
            })
            .into(),
        Item::new("Delete").icon(icon::TRASH).danger().on_pick(says("delete")).into(),
    ]
}

/// It fails the first time.
fn ask(is_ready: bool, more: Option<gpui::AnyView>, window: &mut Window, cx: &mut App) {
    let question = Question::new(
        "Delete message",
        "Delete this message? This can't be undone. Everyone who's in the chat will no longer see it. 😿",
        "Delete",
    );
    let question = if is_ready { question.ready() } else { question };
    let question = match more {
        Some(more) => question.more(more),
        None => question,
    };
    let failed = Cell::new(false);
    let does = move |_: &mut Window, cx: &mut App| {
        println!("picked confirm");
        let is_first = !failed.replace(true);
        let timer = cx.background_executor().timer(Duration::from_millis(300));
        cx.spawn(async move |_| {
            timer.await;
            if is_first {
                Err("Voicaw can't be reached. Check your connection.".into())
            } else {
                Ok(())
            }
        })
    };
    dialog::ask(question, does, window, cx);
}

/// In a dialog, and opens another over it.
struct More;

impl Render for More {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Button::new("another", "Another")
            .called("another")
            .on_press(|_, window, cx| ask(true, None, window, cx))
    }
}

impl Focusable for Pieces {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Pieces {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let right_click = |press: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            menu::open("Pieces", menu::at(press.position), entries(), window, cx);
        };
        div()
            .id("page")
            .named("page")
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(|key: &KeyDownEvent, _, _| {
                println!("the page hears {}", key.keystroke.key)
            })
            .on_mouse_down(MouseButton::Right, right_click)
            .on_mouse_down(MouseButton::Left, |_, _, _| println!("the page is pressed"))
            .child(
                div()
                    .id("under")
                    .named("under")
                    .absolute()
                    .left(px(24.))
                    .top(px(20.))
                    .px(px(12.))
                    .py(px(6.))
                    .bg(colour(cx.colours().accent))
                    .text_color(colour(cx.colours().on_accent))
                    .tooltip(tip("Opens a menu under it"))
                    .on_click(|_, window, cx| {
                        let under = Bounds::new(point(px(24.), px(52.)), size(px(60.), px(36.)));
                        menu::open("Under it", under, entries(), window, cx);
                    })
                    .child("Menu"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(24.))
                    .top(px(80.))
                    .flex()
                    .gap(px(8.))
                    .child(
                        Button::new("ask", "Ask")
                            .called("ask")
                            .on_press(|_, window, cx| ask(false, None, window, cx)),
                    )
                    .child(
                        Button::new("ready", "Ask, ready")
                            .kind(Kind::Secondary)
                            .called("ready")
                            .on_press(|_, window, cx| ask(true, None, window, cx)),
                    )
                    .child(Button::new("two", "Two").kind(Kind::Danger).called("two").on_press(
                        |_, window, cx| {
                            let more = cx.new(|_| More).into();
                            ask(false, Some(more), window, cx);
                        },
                    )),
            )
    }
}

/// What couldn't be loaded, and the strip. Keys do things.
struct Errors {
    focus: FocusHandle,
    strip: Entity<Strip>,
    pane: Option<Entity<Failed>>,
    list: Entity<Failed>,
    server: Server,
}

impl Errors {
    fn new(address: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // `{"id":1,"sid":"s"}`: the pretend server takes anybody.
        let login = Login::read("e30.eyJpZCI6MSwic2lkIjoicyJ9.x");
        let place = Place::new(&format!("http://{address}/api/"), &format!("ws://{address}/"));
        let server = Server::new(place.expect("an address"), login).expect("certificates");
        Connection::of(cx).update(cx, |connection, cx| connection.follow(&server, cx));
        let offline =
            Problem { can_retry: true, ..Problem::new("Voicaw took too long to answer.") };
        let list = cx.new(|cx| {
            Failed::list(offline, window, cx)
                .title("Couldn't load your conversations")
                .on_retry(says("retry of the list"))
        });
        Self { focus: cx.focus_handle(), strip: cx.new(Strip::new), pane: None, list, server }
    }

    fn ask(&self, path: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.server.get(path).done();
        cx.spawn_in(window, async move |errors, cx| {
            let answer = answer.await;
            println!("picked answer {}", answer.is_ok());
            let _ = errors.update_in(cx, |errors, window, cx| {
                errors.pane = answer.err().map(|failure| {
                    let problem = Problem::server(&failure, cx.language());
                    cx.new(|cx| {
                        Failed::pane(problem, window, cx)
                            .title("Couldn't load your messages")
                            .on_retry(says("retry of the pane"))
                    })
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn on_key(&mut self, key: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let words = |text: &str| Problem { can_retry: true, ..Problem::new(text) };
        match key.keystroke.key.as_str() {
            "b" => self.ask("broken?secret=1", window, cx),
            // Only for the strip to hear of it.
            "n" => cx.background_spawn(self.server.get("config").done()).detach(),
            "c" => self.ask("config", window, cx),
            "l" => {
                let (live, mut news) = Live::start(&self.server, Presence::default());
                Connection::of(cx)
                    .update(cx, |connection, _| connection.set_live(Some(Rc::new(live))));
                // Heard for as long as it's there.
                cx.background_spawn(async move { while news.recv().await.is_some() {} }).detach();
            }
            "t" => {
                toast::error("Couldn't save that setting", words("Voicaw couldn't do that."), cx)
            }
            "r" => toast::error_with_retry(
                "Couldn't pin that message",
                words("Something went wrong on Voicaw's side. Try again in a moment. 😿"),
                says("retry of the toast"),
                cx,
            ),
            "o" => {
                let sort = voicaw_client::problem::Sort::Unreachable;
                let unreachable = Problem { sort, ..words("Can't reach Voicaw.") };
                toast::error("Couldn't react", unreachable, cx);
            }
            _ => {}
        }
    }
}

impl Focusable for Errors {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Errors {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .flex()
            .flex_col()
            .child(self.strip.clone())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(div().flex_none().w(px(260.)).child(self.list.clone()))
                    .child(div().flex_1().min_w_0().children(self.pane.clone())),
            )
    }
}

/// What stands for a page, or for the list beside it.
struct Stand {
    focus: FocusHandle,
    route: Option<Route>,
    scroll: ScrollHandle,
}

impl Focusable for Stand {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Stand {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = |name: &'static str, route: Route| {
            let row = div().id(name).named(name).h(px(34.)).px(px(16.)).child(name);
            row.on_click(move |_, _, cx| pages::go(route.clone(), cx))
        };
        let is_long = matches!(self.route, Some(Route::Guild { .. }));
        let all = div().size_full().when(!is_long, |it| it.track_focus(&self.focus));
        match &self.route {
            Some(route) => {
                let said = format!("{route:?}");
                let long = is_long.then(|| {
                    let inside = div().id("inside").track_focus(&self.focus);
                    let inside = inside.child(div().named("long").h(px(4000.)));
                    scrolls("long", &self.scroll, Bar::Page, inside, window, cx).h(px(400.))
                });
                all.bg(colour(cx.colours().bg_elevated))
                    .on_key_down(move |key, _, _| {
                        println!("picked {} on {said}", key.keystroke.key)
                    })
                    .child(div().id("ask").named("ask").w(px(120.)).child("Ask").on_click(
                        |_, window, cx| {
                            let question = Question::new("Leave?", "Really?", "Leave");
                            dialog::ask(question, |_, _| gpui::Task::ready(Ok(())), window, cx);
                        },
                    ))
                    .children(long)
            }
            None => {
                let many = (0..36).map(|n| div().h(px(34.)).px(px(16.)).child(format!("row {n}")));
                let rows = div()
                    .id("inside")
                    .child(row("friends", Route::Friends))
                    .child(row("direct", Route::Direct(2)))
                    .child(row("bot", Route::Bot(3)))
                    .child(row("guild", Route::Guild { guild: 7, channel: Some(9) }))
                    .children(many);
                all.child(scrolls("rows", &self.scroll, Bar::Side, rows, window, cx).size_full())
            }
        }
    }
}

fn layout(cx: &mut App) -> Page {
    let stand = |route, cx: &mut App| {
        cx.new(|cx| Stand { focus: cx.focus_handle(), route, scroll: ScrollHandle::new() })
    };
    let list = stand(None, cx);
    let foot = cx.new(|_| Foot);
    Pages::of(cx).update(cx, |pages, cx| pages.start(Route::Friends, cx));
    let shows = move |route: &Route, _: &mut Window, cx: &mut App| Shown {
        page: Page::new(stand(Some(route.clone()), cx)),
        list: Some(List { view: list.clone().into(), foot: Some(foot.clone().into()) }),
    };
    Page::new(cx.new(|cx| Layout::new(shows, cx)))
}

struct Foot;

impl Render for Foot {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().h(px(52.)).m(px(8.)).rounded(px(8.)).bg(colour(cx.side_colours().bg_elevated))
    }
}

/// What forms are made of. Every change says what's in the field that changed.
struct Forms {
    fields: [Entity<MessageBox>; 4],
    is_ticked: bool,
}

impl Forms {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut made = |kind, label, longest| form::field(kind, label, longest, window, cx);
        let fields = [
            made(Field::Line, "New Username", Some(32)),
            made(Field::Secret, "New Password", None),
            made(Field::Lines, "Tell us why you want to join Voicaw", Some(1000)),
            made(Field::Line, "Untouched", None),
        ];
        for (name, field) in ["line", "secret", "lines", "last"].into_iter().zip(&fields) {
            cx.subscribe(field, move |_, field, event, cx| match event {
                BoxEvent::Submitted => println!("submitted {name}"),
                BoxEvent::Changed { edited: true } => {
                    let text = field.read(cx).editor().text().to_owned();
                    println!("{name} {}", serde_json::Value::from(text));
                }
                _ => {}
            })
            .detach();
        }
        Self { fields, is_ticked: false }
    }
}

impl Focusable for Forms {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.fields[0].focus_handle(cx)
    }
}

impl Render for Forms {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let [line, secret, lines, last] = &self.fields;
        let this = cx.entity();
        let agree = cx.language().pieces("auth.register.agree", None, &[]);
        let agree = form::Check::new("agree", self.is_ticked)
            .text_size(14.)
            .pieces(&agree, |tag| (tag == "terms").then(|| "https://voicaw.com/terms/".into()))
            .on_change(move |is_on, _, cx| {
                println!("ticked {is_on}");
                this.update(cx, |this, cx| {
                    this.is_ticked = is_on;
                    cx.notify();
                });
            });
        let forgot = Button::new("forgot", cx.t("auth.login.forgotPassword"))
            .kind(Kind::Underlined)
            .size(button::Size::Bare)
            .called("forgot")
            .on_press(|_, _, _| println!("forgot"));
        div()
            .ml(px(100.))
            .mt(px(40.))
            .w(px(322.))
            .flex()
            .flex_col()
            .items_start()
            .child(form::framed(line, window, cx).mb(px(8.)).named("line"))
            .child(form::framed(secret, window, cx).mb(px(8.)).named("secret"))
            .child(
                form::framed_lines(form::framed(lines, window, cx), lines, 3., 72., window, cx)
                    .mb(px(8.))
                    .named("lines"),
            )
            .child(form::framed(last, window, cx).mb(px(8.)).named("last"))
            .child(div().mb(px(12.)).child(agree).named("agree"))
            .child(forgot)
    }
}

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    let address = std::env::args().nth(2);
    let theme = Theme::ALL.into_iter().find(|theme| theme.name() == wanted).unwrap_or_default();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        look::start_with(theme, cx);
        cx.set_reduce_motion(std::env::args().any(|arg| arg == "still"));
        let titlebar =
            Some(gpui::TitlebarOptions { title: Some("Voicaw".into()), ..Default::default() });
        let options = WindowOptions { titlebar, ..Default::default() };
        let opened = cx.open_window(options, move |window, cx| {
            let page = match &address {
                Some(address) if address == "layout" => layout(cx),
                Some(address) if address == "form" => {
                    Page::new(cx.new(|cx| Forms::new(window, cx)))
                }
                Some(address) => {
                    let errors = cx.new(|cx| Errors::new(address, window, cx));
                    Page::new(errors)
                }
                None => {
                    let pieces = cx.new(|cx| Pieces { focus: cx.focus_handle() });
                    Page::new(pieces)
                }
            };
            cx.new(|cx| Frame::new(page, window, cx))
        });
        opened.detach_and_log_err(cx);
    });
}
