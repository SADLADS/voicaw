//! A window for one thing only: a video (`videoWindow.js`), or somebody's screen or camera in a call (`streamWindow.js`).
//! Closing it brings that back.

use gpui::{
    AnyWindowHandle, App, Context, Entity, Focusable, KeyDownEvent, Render, SharedString, Task,
    TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowOptions, deferred, div,
    prelude::*, px, relative, size,
};

use crate::assets::FONT;
use crate::frame::{edges, hears_leaving};
use crate::full::Fills;
use crate::look::Looks;
use crate::shell::ID;
use crate::title_bar::TitleBar;
use crate::ui::{TEXT, colour};

const WIDTH: f32 = 1280.;
const HEIGHT: f32 = 760.;

/// What can have one.
pub trait OwnWindow: Fills {
    /// What the window's called.
    fn title(&self, cx: &App) -> SharedString;

    /// Closes it.
    fn bring_back(window: &mut Window, cx: &mut App);
}

struct Own<V> {
    view: Entity<V>,
    bar: Entity<TitleBar>,
}

/// `make` is given the window it's for.
pub fn open<V: OwnWindow>(
    title: SharedString,
    make: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    cx: &mut App,
) -> Task<anyhow::Result<AnyWindowHandle>> {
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
        let view = make(window, cx);
        window.focus(&view.focus_handle(cx), cx);
        window.on_window_should_close(cx, |window, cx| {
            V::bring_back(window, cx);
            false
        });
        cx.new(|cx| {
            cx.observe(&view, |_, _, cx| cx.notify()).detach();
            cx.observe_window_bounds(window, |this: &mut Own<V>, window, cx| {
                let is_full = window.is_fullscreen();
                this.view.update(cx, |view, cx| view.set_full(is_full, cx));
                cx.notify();
            })
            .detach();
            Own { view, bar: cx.new(|cx| TitleBar::called(title, V::bring_back, window, cx)) }
        })
    });
    cx.spawn(async move |_| Ok(opened.await?.into()))
}

pub fn close(window: AnyWindowHandle, cx: &mut App) {
    // Not while it's being drawn. It may be closed already.
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    });
}

impl<V: OwnWindow> Render for Own<V> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.view.read(cx).title(cx);
        self.bar.update(cx, |bar, _| bar.rename(title));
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
            .child(div().relative().flex_1().min_h_0().w_full().child(self.view.clone()))
            .child(hears_leaving(window, cx))
            .children(edges.into_iter().map(|edge| deferred(edge).with_priority(3)))
    }
}
