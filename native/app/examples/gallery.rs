//! Fonts, emoji, icons and colours on one page, to compare with the React app's (e2e/gallery.mjs
//! draws the same page in Chrome): cargo run --example gallery [theme]

use gpui::{
    App, Bounds, Context, FontWeight, Render, Window, WindowBounds, WindowOptions, div, prelude::*,
    px, size,
};
use voicaw_app::{
    assets::{self, Assets, FONT, icon},
    ui::{colour, icon, text},
};
use voicaw_client::theme::{TEXT_BODY, Theme};

struct Gallery(Theme);

const LINES: [&str; 6] = [
    "The quick brown fox jumps over the lazy dog. 0123456789 #*&@ © ® ™",
    "Příliš žluťoučký kůň, Größe, Łódź, İstanbul",
    "Привет! Как дела? Давно не виделись",
    "今日はとても寒いですね。明日は雪が降るかもしれません。",
    "สวัสดีครับ วันนี้อากาศดีมาก ไปกินข้าวกันไหม",
    "🎉 🍕 ❤️ 😂 👋🏽 👨‍👩‍👧‍👦 🏳️‍🌈 🇯🇵 🇬🇧 🏴󠁧󠁢󠁳󠁣󠁴󠁿 ☕ and 1 2 3",
];

const ICONS: [&str; 10] = [
    icon::BELL,
    icon::GEAR,
    icon::HASHTAG,
    icon::HEADPHONES,
    icon::MICROPHONE_SLASH,
    icon::PAPER_PLANE,
    icon::REPLY,
    icon::THUMBTACK,
    icon::TRASH,
    icon::VOLUME_HIGH,
];

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colours = self.0.colours();
        let weights = [400., 500., 600., 700., 800.].map(FontWeight);
        div()
            .size_full()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .bg(colour(colours.bg_base))
            .text_color(colour(colours.fg))
            .font_family(FONT)
            .text_size(px(TEXT_BODY))
            .children(LINES.map(text))
            .children(weights.map(|weight| {
                div()
                    .font_weight(weight)
                    .child(text("Weight: Voicaw, a chat for friends 🐦"))
            }))
            .child(div().italic().child("Slanted: Voicaw, a chat for friends"))
            .child(
                div()
                    .italic()
                    .font_weight(FontWeight::BOLD)
                    .child("Slanted and bold"),
            )
            .child(div().flex().gap(px(14.)).children(ICONS.map(|path| {
                icon(path)
                    .size(px(20.))
                    .text_color(colour(colours.accent_text))
            })))
    }
}

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    let theme = Theme::ALL
        .into_iter()
        .find(|t| t.name() == wanted)
        .unwrap_or_default();
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            assets::load_fonts(cx).expect("the fonts are part of the program");
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(700.), px(560.)),
                })),
                ..Default::default()
            };
            cx.open_window(options, move |_, cx| cx.new(|_| Gallery(theme)))
                .detach_and_log_err(cx);
        });
}
