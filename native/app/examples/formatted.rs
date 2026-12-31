//! A message as it's shown, for compare/formatted.mjs to put beside today's: formatted [theme] [text, instead of
//! formatted.txt]

// What formatted.mjs reads.
#![allow(clippy::print_stdout)]

use std::{ops::Range, rc::Rc};

use gpui::{
    App, Bounds, Context, Entity, ImageSource, Render, Window, WindowOptions, div, prelude::*, px,
};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    known::Known,
    look::{self, Looks},
    message_text::{MessageText, Pressed},
    named::Named,
    selecting::{self, Place, Said, Selection, selectable},
    ui::colour,
};
use voicaw_client::{
    editor::Names,
    server,
    theme::{Colour, Theme},
};

/// compare/formatted.mjs reads it too.
const MESSAGE: &str = include_str!("formatted.txt");

struct Someone;

impl Names for Someone {
    fn person(&self, id: &str) -> Option<String> {
        match id {
            "1" => Some("Me".into()),
            "7" => Some("Ann Smith".into()),
            _ => None,
        }
    }
    fn role(&self, id: &str) -> Option<(String, Option<Colour>)> {
        match id {
            "3" => Some(("Admins".into(), Some(Colour(0xe67e_22ff)))),
            "4" => Some(("Mine".into(), None)),
            _ => None,
        }
    }
    fn channel(&self, id: &str) -> Option<String> {
        (id == "5").then(|| "general".into())
    }
}

impl Known for Someone {
    fn is_me(&self, id: &str) -> bool {
        id == "1"
    }
    fn is_my_role(&self, id: &str) -> bool {
        id == "4"
    }
    fn own_page(&self, link: &str) -> Option<String> {
        server::Place::ours().own_page(link)
    }
    fn linked_channel(&self, link: &str) -> Option<String> {
        let channel = server::Place::ours().own_channel(link)?;
        (channel == ("1", "5")).then(|| "5".into())
    }
    fn emoji(&self, _: &str, _: gpui::Pixels) -> ImageSource {
        icon::BELL.into()
    }
}

/// Several, with a line of `===` between them.
struct Shown(Vec<Entity<MessageText>>, Entity<Selection>);

struct Messages(Vec<Entity<MessageText>>);

impl Said for Messages {
    fn copied(&self, range: Range<Place>, cx: &mut App) -> String {
        let (Place { item: first, .. }, Place { item: last, .. }) = (range.start, range.end);
        let mut text = String::new();
        for (item, message) in (0..).zip(&self.0) {
            if item < first || item > last {
                continue;
            }
            let from = if item == first { (range.start.line, range.start.at) } else { (0, 0) };
            let to = (item == last).then_some((range.end.line, range.end.at));
            message.update(cx, |message, cx| message.copy(from, to, &mut text, cx));
        }
        text
    }
    fn all(&self, cx: &mut App) -> Option<Range<Place>> {
        let (line, at) = self.0.last()?.update(cx, |last, cx| last.end(cx));
        let item = self.0.len() as u64 - 1;
        Some(Place::default()..Place { item, line, at })
    }
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p(px(16.))
            .bg(colour(cx.colours().bg_subtle))
            .font_family(FONT)
            .on_key_down(|event, window, cx| {
                let is_done = selecting::key(event, window, cx);
                // As the window's own frame does.
                if !is_done && event.keystroke.key == "tab" {
                    window.focus_next(cx);
                }
            })
            .child(selectable(
                &self.1,
                div().named("text").children(self.0.iter().cloned()).into_any_element(),
                cx,
            ))
    }
}

fn main() {
    let mut given = std::env::args().skip(1);
    let wanted = given.next().unwrap_or_default();
    let theme = Theme::ALL.into_iter().find(|t| t.name() == wanted).unwrap_or_default();
    let text = given.next().unwrap_or_else(|| MESSAGE.trim_end().to_owned());
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        look::start_with(theme, cx);
        let bounds = Bounds::centered(None, gpui::size(px(620.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Voicaw".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let shown = move |_: &mut Window, cx: &mut App| {
            cx.new(|cx: &mut Context<Shown>| {
                let texts = text.split("\n===\n");
                let messages = texts.map(|text| {
                    let message = cx.new(|cx| MessageText::new(text, true, Rc::new(Someone), cx));
                    let say =
                        |_: &mut Shown, _, Pressed(target): &Pressed, _: &mut Context<Shown>| {
                            println!("pressed {target:?}");
                        };
                    cx.subscribe(&message, say).detach();
                    message
                });
                let messages: Vec<_> = messages.collect();
                let selection = Selection::new(Rc::new(Messages(messages.clone())), cx);
                for (item, message) in (0..).zip(&messages) {
                    message.update(cx, |message, cx| message.selectable(&selection, item, cx));
                }
                Shown(messages, selection)
            })
        };
        cx.open_window(options, shown).detach_and_log_err(cx);
    });
}
