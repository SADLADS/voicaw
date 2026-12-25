//! The pieces the window's made of, in the window's own frame, for compare/pieces.mjs to use and photograph:
//! pieces [theme]

// What pieces.mjs reads.
#![allow(clippy::print_stdout)]

use std::cell::Cell;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, Render, Window,
    WindowOptions, div, point, prelude::*, px, size,
};
use voicaw_app::{
    assets::{self, Assets, icon},
    button::{Button, Kind},
    dialog::{self, Question},
    frame::Frame,
    look::{self, Looks},
    menu::{self, Entry, Item},
    named::Named,
    ui::{colour, tip},
};
use voicaw_client::{settings::Keeping, theme::Theme};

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

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    let theme = Theme::ALL.into_iter().find(|theme| theme.name() == wanted).unwrap_or_default();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        let mut settings = Keeping::nowhere();
        settings.change(|settings| {
            settings.set_seasons(false, (2026, 1));
            settings.set_theme(theme.into());
        });
        look::start(settings, cx);
        let titlebar =
            Some(gpui::TitlebarOptions { title: Some("Voicaw".into()), ..Default::default() });
        let options = WindowOptions { titlebar, ..Default::default() };
        let opened = cx.open_window(options, |window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let page = cx.new(|_| Pieces { focus }).into();
            cx.new(|cx| Frame::new(page, window, cx))
        });
        opened.detach_and_log_err(cx);
    });
}
