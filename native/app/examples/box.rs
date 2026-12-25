//! The message box alone, for compare/box.mjs to press keys in. F5 puts the next text of the JSON
//! list in the file named first into it (the second argument is a theme); F6 says what's in it and F7 what's underlined; Enter says that it was
//! sent. Every edit says what's in it now: an input method keeps F6 for itself.

// What box.mjs reads.
#![allow(clippy::print_stdout)]

use std::rc::Rc;

use gpui::{
    App, Context, Entity, Focusable, ImageSource, KeyDownEvent, Render, SharedString,
    TitlebarOptions, Window, WindowOptions, div, prelude::*, px,
};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    known::Known,
    message_box::{Around, BoxEvent, MessageBox},
    named::Named,
    spelling::Spelling,
    ui::colour,
};
use voicaw_client::{
    editor::Names,
    spelling::Language,
    theme::{Colour, Theme},
};

struct Someone;

impl Names for Someone {
    fn person(&self, id: &str) -> Option<String> {
        (id == "7").then(|| "Ann Smith".into())
    }
    fn role(&self, _: &str) -> Option<(String, Option<Colour>)> {
        None
    }
    fn channel(&self, _: &str) -> Option<String> {
        None
    }
}

impl Known for Someone {
    fn time(&self, _: i64, _: Option<char>) -> String {
        "in 3 hours".into()
    }
    fn emoji(&self, _: &str) -> ImageSource {
        icon::BELL.into()
    }
}

impl Around for Someone {
    fn label(&self) -> SharedString {
        "Message".into()
    }
    fn clean_links(&self, text: &str) -> String {
        text.replace("?utm_source=x", "")
    }
}

struct Page {
    theme: Theme,
    texts: std::vec::IntoIter<String>,
    message_box: Entity<MessageBox>,
}

impl Page {
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "f5" => {
                let text = self.texts.next().unwrap_or_default();
                self.message_box.update(cx, |this, cx| {
                    this.edit(window, cx, |editor| editor.set(&text, &Someone));
                });
            }
            "f6" => {
                let message = self.message_box.read(cx).editor().message();
                println!("text {}", serde_json::Value::from(message));
            }
            "f7" => {
                let this = self.message_box.read(cx);
                let words = this.misspelled().map(|range| &this.editor().text()[range.clone()]);
                println!("wrong {}", serde_json::Value::from_iter(words));
            }
            _ => {}
        }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p(px(20.))
            .bg(colour(self.theme.colours().bg_elevated))
            .font_family(FONT)
            .on_key_down(cx.listener(Self::key))
            .child(div().child(self.message_box.clone()).named("box"))
    }
}

fn main() {
    let file = std::env::args().nth(1).expect("a file with the texts");
    let texts = std::fs::read(file).expect("the file with the texts");
    let texts: Vec<String> = serde_json::from_slice(&texts).expect("a list of texts");
    let theme = std::env::args().nth(2);
    let theme = Theme::ALL.into_iter().find(|t| Some(t.name()) == theme.as_deref());
    let theme = theme.unwrap_or_default();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        voicaw_app::look::start_with(theme, cx);
        let spelling = Spelling::shared(cx);
        spelling.update(cx, |it, cx| it.set_language(Some(Language::British), cx));
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some("Voicaw".into()), ..Default::default() }),
            ..Default::default()
        };
        let page = move |window: &mut Window, cx: &mut App| {
            let made = |cx: &mut Context<MessageBox>| {
                let placeholder = "Send a message to Ann Smith".into();
                MessageBox::new("", None, placeholder, Rc::new(Someone), window, cx)
            };
            let message_box = cx.new(made);
            let focus = message_box.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
            cx.new(|cx| {
                cx.subscribe(&message_box, |_, message_box, event, cx| match event {
                    BoxEvent::Submitted => println!("submitted"),
                    BoxEvent::Changed { edited: true } => {
                        let message = message_box.read(cx).editor().message();
                        println!("now {}", serde_json::Value::from(message));
                    }
                    _ => {}
                })
                .detach();
                Page { theme, texts: texts.into_iter(), message_box }
            })
        };
        cx.open_window(options, page).detach_and_log_err(cx);
    });
}
