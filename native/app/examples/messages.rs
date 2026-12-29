//! A chat's messages, for compare/messages.mjs to put beside today's: messages [theme] [compact]

// What messages.mjs reads.
#![allow(clippy::print_stdout)]

use std::{ops::Range, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, Context, Entity, ImageSource, Render, Window, WindowOptions, div, prelude::*, px,
};
use serde_json::{Value, json};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    known::Known,
    look::{self, Looks},
    message_text::Pressed,
    messages::MessageRow,
    named::Named,
    selecting::{self, Place, Said, Selection, selectable},
    ui::colour,
};
use voicaw_client::{
    chat::{Display, Message, rows},
    editor::Names,
    theme::{Colour, Theme},
};

struct Someone;

impl Names for Someone {
    fn person(&self, id: &str) -> Option<String> {
        match id {
            "1" => Some("Me".into()),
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
    fn username(&self, id: &str) -> Option<String> {
        (id == "7").then(|| "ann".into())
    }
    fn shade(&self, id: &str) -> Option<Colour> {
        (id == "7").then_some(Colour(0xe67e_22ff))
    }
    fn emoji(&self, _: &str) -> ImageSource {
        icon::BELL.into()
    }
}

struct Shown(Vec<Entity<MessageRow>>, Entity<Selection>);

struct Messages(Vec<Entity<MessageRow>>);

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
            message.update(cx, |it, cx| it.copy((from, to), item == first, &mut text, cx));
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
            .bg(colour(cx.colours().bg_subtle))
            .font_family(FONT)
            .on_key_down(|event, window, cx| {
                selecting::key(event, window, cx);
            })
            .child(selectable(
                &self.1,
                div().named("rows").pt(px(16.)).children(self.0.iter().cloned()).into_any_element(),
                cx,
            ))
    }
}

fn message(id: usize, of: &Value) -> Arc<Message> {
    let is = |what: &str| of[what] == true;
    let body = if is("forged") { json!("Forged") } else { json!({ "Text": of["text"] }) };
    let message = json!({
        "id": { "Stored": id }, "by": of["by"], "by_name": of["name"], "at": of["at"], "body": body,
        "is_edited": is("edited"), "pin": is("pinned").then(|| json!({ "at": 1 })), "reactions": [],
        "embeds": [], "is_misplaced": is("misplaced"), "is_unsigned": is("unsigned"),
    });
    serde_json::from_value(message).expect("a message")
}

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let is_given = |name: &str| given.iter().any(|one| one == name);
    let theme = Theme::ALL.into_iter().find(|theme| is_given(theme.name())).unwrap_or_default();
    let display = if is_given("compact") { Display::Compact } else { Display::Cozy };
    let file: Vec<Value> =
        serde_json::from_str(include_str!("messages.json")).expect("the messages");
    let messages: Vec<_> = (1..).zip(&file).map(|(id, of)| message(id, of)).collect();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        look::start_with(theme, cx);
        cx.change_settings(|settings| settings.messages = display);
        let bounds = Bounds::centered(None, gpui::size(px(620.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Voicaw".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let zone = jiff::tz::TimeZone::system();
        let rows = rows(&messages, |message| message.is_misplaced, false, &zone);
        let shown = move |_: &mut Window, cx: &mut App| {
            cx.new(|cx: &mut Context<Shown>| {
                let known: Rc<dyn Known> = Rc::new(Someone);
                let rows = rows.into_iter().map(|row| {
                    let row = cx.new(|cx| MessageRow::new(row, known.clone(), cx));
                    let say =
                        |_: &mut Shown, _, Pressed(target): &Pressed, _: &mut Context<Shown>| {
                            println!("pressed {target:?}");
                        };
                    cx.subscribe(&row, say).detach();
                    row
                });
                let rows: Vec<_> = rows.collect();
                let selection = Selection::new(Rc::new(Messages(rows.clone())), cx);
                for (item, row) in (0..).zip(&rows) {
                    row.update(cx, |row, cx| row.selectable(&selection, item, cx));
                }
                Shown(rows, selection)
            })
        };
        cx.open_window(options, shown).detach();
    });
}
