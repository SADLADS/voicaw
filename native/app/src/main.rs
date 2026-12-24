#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{env, process::ExitCode};

use gpui::{App, Context, Render, Window, div, prelude::*};
use voicaw_app::{
    assets::{self, Assets},
    shell::{self, Shell},
    ui::colour,
};
use voicaw_client::theme::Theme;
use voicaw_desktop::only::Only;

struct Root;

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(colour(Theme::default().colours().bg_base))
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    // Before anything else: that process is only for drawing (voicaw_pdf says why).
    if arguments.first().is_some_and(|first| first == voicaw_pdf::ARGUMENT) {
        return voicaw_pdf::serve();
    }
    let only = match shell::folder().map(|folder| Only::claim(&folder)) {
        // The one that runs comes forward.
        Some(Ok(None)) => return ExitCode::SUCCESS,
        Some(Ok(only)) => only,
        // Better twice than not at all.
        Some(Err(_)) | None => None,
    };
    let hidden = arguments.iter().any(|argument| argument == shell::HIDDEN);
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        let root = cx.new(|_| Root);
        Shell::start(root, only, hidden, cx);
    });
    ExitCode::SUCCESS
}
