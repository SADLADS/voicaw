//! For compare/overlay.py and windows/overlay.ps1. `overlay game`: a window that fills the screen, as a game's
//! does. `overlay over`: a window of the app's and the overlay, told what to do on standard input. Both say what
//! they get.

#![allow(clippy::print_stdout, clippy::expect_used)]

use std::{io, thread};

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, Render,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, rgba, size,
};
use voicaw_app::overlay::{Corner, Overlay, Screen, Shown};
use voicaw_desktop::{
    Place,
    keyboard::{Keyboard, Wanted},
};

struct Page {
    name: &'static str,
    focus: FocusHandle,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = self.name;
        let page = div()
            .size_full()
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, _, _| {
                println!("{name} click")
            })
            .on_key_down(move |event: &KeyDownEvent, _, _| {
                println!("{name} {}", event.keystroke.key)
            });
        match name {
            "game" => page.bg(rgb(0x2060c0)),
            "app" => page.bg(rgb(0xc0c0c0)),
            // Half solid at the top, nothing at the bottom.
            "locked" => page.child(div().h(px(40.)).bg(rgba(0xff000080))),
            _ => page.bg(rgba(0x00000080)).child(div().size(px(40.)).bg(rgb(0x00ff00))),
        }
    }
}

fn open(name: &'static str, bounds: WindowBounds, cx: &mut App) {
    let titlebar = Some(TitlebarOptions { title: Some(name.into()), ..Default::default() });
    let options = WindowOptions { window_bounds: Some(bounds), titlebar, ..Default::default() };
    let page = move |window: &mut Window, cx: &mut App| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        window.activate_window();
        cx.new(|_| Page { name, focus })
    };
    cx.open_window(options, page).detach_and_log_err(cx);
}

fn main() {
    let is_game = std::env::args().nth(1).as_deref() == Some("game");
    gpui_platform::application().run(move |cx: &mut App| {
        let display = cx.displays().into_iter().next().expect("a screen");
        let bounds = display.bounds();
        if is_game {
            return open("game", WindowBounds::Fullscreen(bounds), cx);
        }
        let small = size(px(300.), px(200.));
        open("app", WindowBounds::Windowed(Bounds::centered(None, small, cx)), cx);
        let screen = Screen { id: Some(display.id()), bounds };
        let (tell, mut told) = unbounded::<String>();
        let pressed = tell.clone();
        thread::spawn(move || {
            for line in io::stdin().lines().map_while(Result::ok) {
                let _ = tell.unbounded_send(line);
            }
        });
        let app = voicaw_desktop::App { id: "voicaw".into(), name: "Voicaw".into() };
        let mut keyboard = Keyboard::new(app, Place::Desktop, move |_| {
            let _ = pressed.unbounded_send("unlock".into());
        });
        cx.spawn(async move |cx| {
            let shortcut = "Control+Shift+O".parse().expect("a shortcut");
            let about = "Unlock the overlay".into();
            let wanted = Wanted { name: "overlay".into(), about, shortcut, only_try: false };
            println!("missing {:?}", keyboard.set_shortcuts(vec![wanted]).await);
            let mut overlay: Option<Overlay> = None;
            while let Some(line) = told.next().await {
                let height =
                    |line: &str| line.split(' ').nth(1).and_then(|it| it.parse().ok()).map(px);
                let size = size(px(200.), height(&line).unwrap_or(px(80.)));
                let shown = match line.split(' ').next() {
                    Some("lock") => Shown::Locked(Corner::BottomRight, size),
                    Some("unlock") => Shown::Unlocked,
                    Some("size") => {
                        cx.update(|cx| overlay.iter_mut().for_each(|it| it.set_size(size, cx)));
                        continue;
                    }
                    _ => {
                        cx.update(|cx| overlay.take().into_iter().for_each(|it| it.close(cx)));
                        println!("closed");
                        continue;
                    }
                };
                let next = cx.update(|cx| {
                    let name = if shown == Shown::Unlocked { "unlocked" } else { "locked" };
                    let page = cx.new(|cx| Page { name, focus: cx.focus_handle() });
                    let focus = page.read(cx).focus.clone();
                    (Overlay::open(page, shown, screen, cx), focus)
                });
                match next.0.await {
                    Ok(opened) => {
                        // The new one's there before the old one goes.
                        let before = overlay.replace(opened);
                        cx.update(|cx| {
                            overlay.iter().for_each(|it| it.focus(&next.1, cx));
                            before.into_iter().for_each(|it| it.close(cx));
                        });
                        println!("open");
                    }
                    Err(error) => println!("none: {error}"),
                }
            }
        })
        .detach();
    });
}
