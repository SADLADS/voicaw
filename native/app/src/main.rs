#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! The native desktop app's window. Everything that isn't drawing lives in `voicaw-client`.

mod bench;

use gpui::{
    App, Bounds, Context, Render, TitlebarOptions, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, rgb, size,
};

struct Root;

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0x31_33_38))
    }
}

fn open_window(cx: &mut App) {
    // Never bigger than the screen, or the title bar ends up above its top.
    let wanted = size(px(1280.), px(800.));
    let room = cx
        .primary_display()
        .map_or(wanted, |display| display.visible_bounds().size);
    let bounds = Bounds::centered(None, wanted.min(&room), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Voicaw".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        window.on_next_frame(|_, _| bench::mark("first-frame"));
        cx.new(|_| Root)
    })
    .detach_and_log_err(cx);
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        open_window(cx);
        cx.activate(true);
    });
}
