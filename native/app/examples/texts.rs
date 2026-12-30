//! Lines as the message box shows them, to compare with today's app (compare/texts.mjs puts them
//! side by side): cargo run --example texts [theme]

use std::rc::Rc;

use gpui::{
    App, Context, ImageSource, Render, SharedString, TitlebarOptions, Window, WindowOptions, div,
    prelude::*, px,
};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    known::Known,
    message_box::{
        Around,
        look::{line, object, paragraph},
    },
    rich_text::{Paragraph, RichText},
    ui::colour,
};
use voicaw_client::{
    editor::{Content, Names, preview::preview},
    theme::{Colour, Theme},
};

/// compare/texts.mjs reads it too.
const MESSAGE: &str = include_str!("texts.txt");

struct Someone;

impl Names for Someone {
    fn person(&self, id: &str) -> Option<String> {
        (id == "7").then(|| "Ann Smith".into())
    }
    fn role(&self, id: &str) -> Option<(String, Option<Colour>)> {
        (id == "3").then(|| ("Admins".into(), Some(Colour(0xe67e_22ff))))
    }
    fn channel(&self, id: &str) -> Option<String> {
        (id == "5").then(|| "general".into())
    }
}

impl Known for Someone {
    fn emoji(&self, _: &str) -> ImageSource {
        icon::BELL.into()
    }
}

impl Around for Someone {
    fn label(&self) -> SharedString {
        "Message".into()
    }
    fn clean_links(&self, text: &str) -> String {
        text.to_owned()
    }
}

struct Texts {
    theme: Theme,
    content: Content,
    lines: Vec<(std::ops::Range<usize>, voicaw_client::editor::preview::Line, Rc<Paragraph>)>,
}

impl Texts {
    fn new(theme: Theme) -> Self {
        let content = Content::parse(MESSAGE.trim_end(), &Someone);
        let mut start = 0;
        let lines = content.text().split('\n').zip(preview(content.text()));
        let lines = lines.map(|(text, shown)| {
            let range = start..start + text.len();
            start = range.end + 1;
            let made = paragraph(
                &content,
                range.clone(),
                &shown,
                None,
                (px(16.), px(24.)),
                theme.colours(),
            );
            (range, shown, Rc::new(made))
        });
        let lines = lines.collect();
        Self { theme, content, lines }
    }
}

impl Render for Texts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = self.theme.colours();
        let lines = self.lines.iter().map(|(range, shown, paragraph)| {
            let objects = self.content.objects(range.clone()).iter();
            let objects = objects.map(|one| object(one, colours, &Someone, cx)).collect();
            line(RichText::new(paragraph.clone(), objects), shown.block, colours)
        });
        div()
            .size_full()
            .p(px(8.))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .font_family(FONT)
            .children(lines)
    }
}

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    let theme = Theme::ALL.into_iter().find(|t| t.name() == wanted).unwrap_or_default();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        voicaw_app::look::start_with(theme, cx);
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some("Voicaw".into()), ..Default::default() }),
            ..Default::default()
        };
        cx.open_window(options, move |_, cx| cx.new(|_| Texts::new(theme))).detach_and_log_err(cx);
    });
}
