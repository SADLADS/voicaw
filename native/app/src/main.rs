#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{env, process::ExitCode};

use gpui::{
    App, Bounds, Context, Render, TitlebarOptions, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, size,
};
use voicaw_app::{
    assets::{self, Assets},
    bench,
    ui::colour,
};
use voicaw_client::theme::Theme;

struct Root;

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(colour(Theme::default().colours().bg_base))
    }
}

fn open_window(cx: &mut App) {
    // Never bigger than the screen, or the title bar ends up above its top. The bounds are the
    // inside of the window: its title bar goes above them, so there's room for one at each end.
    const TITLE_BAR: f32 = 40.;
    let wanted = size(px(1280.), px(800.));
    let room = cx.primary_display().map_or(wanted, |display| {
        let screen = display.visible_bounds().size;
        size(screen.width, screen.height - px(2. * TITLE_BAR))
    });
    let bounds = Bounds::centered(None, wanted.min(&room), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        // A video goes on smoothly while another window's used, and nothing's drawn without a reason anyway.
        inactive_frame_interval: None,
        titlebar: Some(TitlebarOptions { title: Some("Voicaw".into()), ..Default::default() }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        window.on_next_frame(|_, _| bench::mark("first-frame"));
        cx.new(|_| Root)
    })
    .detach_and_log_err(cx);
}

fn main() -> ExitCode {
    // Before anything else: that process is only for drawing (voicaw_pdf says why).
    if env::args().nth(1).as_deref() == Some(voicaw_pdf::ARGUMENT) {
        return voicaw_pdf::serve();
    }
    gpui_platform::application().with_assets(Assets).run(|cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        open_window(cx);
        cx.activate(true);
    });
    ExitCode::SUCCESS
}
