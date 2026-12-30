#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{env, process::ExitCode};

use gpui::{App, prelude::*};
use voicaw_app::links;
use voicaw_app::{
    assets::{self, Assets},
    frame::Page,
    front::Front,
    look,
    session::Sessions,
    shell::{self, Shell},
};
use voicaw_client::settings::Keeping;
use voicaw_desktop::only::Only;

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    // Before anything else: that process is only for drawing (voicaw_pdf says why).
    if arguments.first().is_some_and(|first| first == voicaw_pdf::ARGUMENT) {
        return voicaw_pdf::serve();
    }
    if arguments.first().is_some_and(|first| first == voicaw_web::ARGUMENT) {
        return voicaw_web::serve();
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
        if let Some(folder) = shell::folder() {
            links::start(&folder, cx);
        }
        Sessions::start(shell::folder(), cx);
        let front = cx.new(Front::new);
        Shell::start(Page::new(front), only, hidden, cx);
    });
    ExitCode::SUCCESS
}
