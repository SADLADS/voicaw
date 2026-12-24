//! Something of each kind to click, type into and scroll, for compare/driven.mjs to check that
//! compare/drive.mjs really does those things.

// What driven.mjs reads.
#![allow(clippy::print_stdout)]

use gpui::{
    App, Context, FocusHandle, KeyDownEvent, MouseButton, Render, TitlebarOptions, Window,
    WindowOptions, div, prelude::*, px,
};
use voicaw_app::{
    assets::{self, Assets, FONT},
    named::Named,
    ui::colour,
};
use voicaw_client::theme::Theme;

struct Driven {
    focus: FocusHandle,
    clicks: usize,
    right_clicks: usize,
    typed: String,
}

impl Render for Driven {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = Theme::default().colours();
        println!(
            "state {} {} {:?}",
            self.clicks, self.right_clicks, self.typed
        );
        div()
            .size_full()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .bg(colour(colours.bg_base))
            .text_color(colour(colours.fg))
            .font_family(FONT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                match &key.key_char {
                    Some(text) if !key.modifiers.control => this.typed.push_str(text),
                    _ => {
                        let ctrl = if key.modifiers.control { "ctrl-" } else { "" };
                        this.typed.push_str(&format!("<{ctrl}{}>", key.key));
                    }
                }
                cx.notify();
            }))
            .child(
                div()
                    .id("button")
                    .w(px(200.))
                    .p(px(10.))
                    .bg(colour(colours.accent))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| {
                            this.right_clicks += 1;
                            cx.notify();
                        }),
                    )
                    .child("A button")
                    .named("button"),
            )
            .when(self.clicks == 1, |page| {
                page.child(div().child("Once").named("once"))
            })
            .child(
                div()
                    .id("list")
                    .h(px(200.))
                    .overflow_y_scroll()
                    .children((0..50).map(|n| div().child(format!("Row {n}"))))
                    .child(div().child("The last row").named("last row")),
            )
    }
}

fn main() {
    gpui_platform::application()
        .with_assets(Assets)
        .run(|cx: &mut App| {
            assets::load_fonts(cx).expect("the fonts are part of the program");
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Voicaw".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            cx.open_window(options, |window, cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                cx.new(|_| Driven {
                    focus,
                    clicks: 0,
                    right_clicks: 0,
                    typed: String::new(),
                })
            })
            .detach_and_log_err(cx);
        });
}
