#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{env, process::ExitCode};

use gpui::{App, Context, FocusHandle, Focusable, Render, Window, div, prelude::*};
use voicaw_app::{
    assets::{self, Assets},
    frame::Page,
    look,
    shell::{self, Shell},
};
use voicaw_client::settings::Keeping;
use voicaw_desktop::only::Only;

struct Root(FocusHandle);

impl Focusable for Root {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.0)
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
    // The theme's needed for the first picture.
    let settings = shell::folder().map_or_else(Keeping::nowhere, |folder| Keeping::open(&folder));
    let hidden = arguments.iter().any(|argument| argument == shell::HIDDEN);
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        assets::load_fonts(cx).expect("the fonts are part of the program");
        look::start(settings, cx);
        let root = cx.new(|cx| Root(cx.focus_handle()));
        Shell::start(Page::new(root, cx), only, hidden, cx);
    });
    ExitCode::SUCCESS
}
