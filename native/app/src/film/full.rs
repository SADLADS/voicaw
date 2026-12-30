//! Over all of the screen.

use gpui::{
    App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Render,
    Window, div, prelude::*,
};

use super::{Film, PopOut};
use crate::frame::{self, Over, keep_inside};

struct Full {
    film: Entity<Film>,
    focus: FocusHandle,
    /// The window was as large before.
    was_full: bool,
    /// It has been since.
    has_been: bool,
}

/// What asks for the one that's there to go.
struct Leave;

impl EventEmitter<Leave> for Film {}

pub fn toggle(film: Entity<Film>, is_full: bool, window: &mut Window, cx: &mut Context<Film>) {
    if is_full {
        return cx.emit(Leave);
    }
    let was_full = window.is_fullscreen();
    let view = cx.new(|cx| {
        cx.subscribe(&film, |_, _, _: &Leave, cx| cx.emit(DismissEvent)).detach();
        cx.subscribe(&film, |_, _, _: &PopOut, cx| cx.emit(DismissEvent)).detach();
        cx.observe_window_bounds(window, |this: &mut Full, window, cx| {
            // However else somebody made it smaller again.
            let is_full = window.is_fullscreen();
            if this.has_been && !is_full {
                cx.emit(DismissEvent);
            }
            this.has_been |= is_full;
        })
        .detach();
        // Whichever way it goes.
        cx.on_release_in(window, |this: &mut Full, window, cx| {
            if window.is_fullscreen() && !this.was_full {
                window.toggle_fullscreen();
            }
            this.film.update(cx, |film, cx| {
                film.set_full(false, cx);
            });
        })
        .detach();
        Full { film: film.clone(), focus: cx.focus_handle(), was_full, has_been: was_full }
    });
    if !was_full {
        window.toggle_fullscreen();
    }
    frame::open_over(view, window, cx);
    // Its message has room for it until it's back.
    window.defer(cx, move |_, cx| {
        film.update(cx, |film, cx| {
            film.set_full(true, cx);
        });
    });
}

impl EventEmitter<DismissEvent> for Full {}

impl Focusable for Full {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.film.read(cx).focus.clone()
    }
}

impl Over for Full {
    fn own_focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn is_page(&self) -> bool {
        true
    }

    fn is_all(&self) -> bool {
        true
    }
}

impl Render for Full {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "tab" => keep_inside(&this.focus, event.keystroke.modifiers.shift, window, cx),
                "escape" => cx.emit(DismissEvent),
                _ => return,
            }
            cx.stop_propagation();
        });
        div()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(key)
            .bg(gpui::black())
            .child(self.film.clone())
    }
}
