//! A video in a window of its own (`videoWindow.js`). Closing it brings the video back.

use gpui::{
    AnyWindowHandle, App, Context, Entity, Focusable, KeyDownEvent, Render, Task, TitlebarOptions,
    Window, WindowBounds, WindowDecorations, WindowOptions, deferred, div, prelude::*, px,
    relative, size,
};

use super::{Away, Film};
use crate::assets::FONT;
use crate::frame::edges;
use crate::full::Fills;
use crate::look::Looks;
use crate::shell::ID;
use crate::title_bar::TitleBar;
use crate::ui::{TEXT, colour};

const WIDTH: f32 = 1280.;
const HEIGHT: f32 = 760.;

struct Own {
    film: Entity<Film>,
    bar: Entity<TitleBar>,
}

pub fn open(film: Entity<Film>, cx: &mut App) -> Task<anyhow::Result<AnyWindowHandle>> {
    let title = cx.t_with("media.video.windowTitleOf", &[("name", film.read(cx).name())]);
    let screen = cx
        .active_window()
        .and_then(|window| window.update(cx, |_, window, cx| window.display(cx)).ok().flatten());
    // Never larger than its screen.
    let room = screen.as_ref().map(|screen| screen.bounds().size);
    let whole = size(px(WIDTH), px(HEIGHT));
    let whole = room.map_or(whole, |room| whole.min(&room));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(screen.as_ref().map(|it| it.id()), whole, cx)),
        window_min_size: Some(size(px(320.), px(240.))),
        display_id: screen.map(|it| it.id()),
        app_id: Some(ID.into()),
        // It's to be looked at while another one's used.
        inactive_frame_interval: None,
        titlebar: Some(TitlebarOptions {
            title: Some(title.clone()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        window.focus(&film.focus_handle(cx), cx);
        window.on_window_should_close(cx, |window, cx| {
            bring_back(window, cx);
            false
        });
        cx.new(|cx| {
            cx.observe_window_bounds(window, |this: &mut Own, window, cx| {
                let is_full = window.is_fullscreen();
                this.film.update(cx, |film, cx| film.set_full(is_full, cx));
                cx.notify();
            })
            .detach();
            Own { film, bar: cx.new(|cx| TitleBar::called(title, bring_back, window, cx)) }
        })
    });
    cx.spawn(async move |_| Ok(opened.await?.into()))
}

/// Which closes it.
fn bring_back(_: &mut Window, cx: &mut App) {
    Away::of(cx).update(cx, Away::bring_back);
}

impl Render for Own {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_full = window.is_fullscreen();
        let edges = if is_full { Vec::new() } else { edges(window) };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(gpui::black())
            .text_color(colour(cx.colours().fg))
            .font_family(FONT)
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                let held = event.keystroke.modifiers;
                match event.keystroke.key.as_str() {
                    "tab" if held.control || held.alt || held.platform => {}
                    "tab" if held.shift => window.focus_prev(cx),
                    "tab" => window.focus_next(cx),
                    "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
                    _ => {}
                }
            })
            .when(!is_full, |it| it.child(self.bar.clone()))
            .child(div().relative().flex_1().min_h_0().w_full().child(self.film.clone()))
            .children(edges.into_iter().map(|edge| deferred(edge).with_priority(3)))
    }
}
