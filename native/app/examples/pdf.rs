//! A PDF in a window, for compare/pdf.mjs and bench.py: a file, then perhaps a zoom (as in the reader's
//! menu) and a theme.

// What they read.
#![allow(clippy::print_stdout)]

use std::process::ExitCode;
use std::{env, fs};

use gpui::{
    App, Context, Entity, KeyDownEvent, Render, TitlebarOptions, Window, WindowOptions, div,
    prelude::*,
};
use voicaw_app::{
    pdf::{Drawer, PdfPages, Zoom},
    ui::colour,
};
use voicaw_client::theme::Theme;

struct Page {
    theme: Theme,
    pages: Entity<PdfPages>,
    focus: gpui::FocusHandle,
}

impl Page {
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pages.update(cx, |pages, cx| {
            let (page, scale) = (pages.page(), pages.scale());
            match event.keystroke.key.as_str() {
                "pagedown" => pages.go_to(page + 1, cx),
                "pageup" => pages.go_to(page.saturating_sub(1), cx),
                "up" => pages.set_zoom(Zoom::Scale(scale * 1.2), cx),
                "down" => pages.set_zoom(Zoom::Scale(scale / 1.2), cx),
                "home" => pages.go_to(0, cx),
                "end" => pages.go_to(usize::MAX, cx),
                "f" => pages.set_zoom(Zoom::Page, cx),
                "a" => pages.set_zoom(Zoom::Auto, cx),
                _ => println!("on page {} at {:.0}%", page + 1, scale * 100.),
            }
        });
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(colour(self.theme.colours().bg_base))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(self.pages.clone())
    }
}

fn main() -> ExitCode {
    let mut arguments = env::args().skip(1);
    let file = arguments.next().expect("a PDF");
    if file == voicaw_pdf::ARGUMENT {
        return voicaw_pdf::serve();
    }
    let zoom = match arguments.next().as_deref() {
        None | Some("auto") => Zoom::Auto,
        Some("page-width") => Zoom::Width,
        Some("page-fit") => Zoom::Page,
        Some(scale) => Zoom::Scale(scale.parse().expect("a zoom")),
    };
    let theme = arguments.next();
    let theme = Theme::ALL.into_iter().find(|t| Some(t.name()) == theme.as_deref());
    let theme = theme.unwrap_or_default();
    gpui_platform::application().run(move |cx: &mut App| {
        voicaw_app::look::start_with(theme, cx);
        let pdf = fs::read(file).expect("the PDF").into();
        let (drawer, told) = Drawer::open(pdf, Default::default()).expect("a PDF that opens");
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some("Voicaw".into()), ..Default::default() }),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let pages = cx.new(|cx| PdfPages::new(drawer, told, zoom, None, cx));
            cx.new(|_| Page { theme, pages, focus })
        })
        .detach_and_log_err(cx);
    });
    ExitCode::SUCCESS
}
