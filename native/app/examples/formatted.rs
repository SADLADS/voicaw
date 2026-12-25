//! A message as it's shown, for compare/formatted.mjs to put beside today's: formatted [theme] [text, instead of
//! formatted.txt]

// What formatted.mjs reads.
#![allow(clippy::print_stdout)]

use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Entity, ImageSource, Render, Window, WindowOptions, div, prelude::*, px,
};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    known::Known,
    look::{self, Looks},
    message_text::{MessageText, Pressed},
    named::Named,
    ui::colour,
};
use voicaw_client::{
    editor::Names,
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
    fn time(&self, _: i64, _: Option<char>) -> String {
        "a year ago".into()
    }
    fn emoji(&self, _: &str) -> ImageSource {
        icon::BELL.into()
    }
}

struct Shown(Entity<MessageText>);

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p(px(16.))
            .bg(colour(cx.colours().bg_subtle))
            .font_family(FONT)
            .child(div().named("text").child(self.0.clone()))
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
                let message = cx.new(|cx| MessageText::new(&text, true, Rc::new(Someone), cx));
                cx.subscribe(&message, |_, _, Pressed(target), _| println!("pressed {target:?}"))
                    .detach();
                Shown(message)
            })
        };
        cx.open_window(options, shown).detach_and_log_err(cx);
    });
}
