//! Over all of the screen: a video, or somebody's screen or camera in a call.

use gpui::{
    App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Render,
    Window, div, prelude::*,
};

use crate::frame::{self, Over, keep_inside};

/// What can be that large. It's drawn there and nowhere else meanwhile.
pub trait Fills: Render + Focusable + EventEmitter<Leave> {
    fn set_full(&mut self, is_full: bool, cx: &mut Context<Self>);
}

struct Full<V> {
    fills: Entity<V>,
    focus: FocusHandle,
    /// The window was as large before.
    was_full: bool,
    /// It has been since.
    has_been: bool,
}

/// It isn't to be that large any more.
pub struct Leave;

pub fn toggle<V: Fills>(fills: Entity<V>, is_full: bool, window: &mut Window, cx: &mut Context<V>) {
    if is_full {
        return cx.emit(Leave);
    }
    let was_full = window.is_fullscreen();
    let view = cx.new(|cx| {
        cx.subscribe(&fills, |_, _, _: &Leave, cx| cx.emit(DismissEvent)).detach();
        cx.observe_window_bounds(window, |this: &mut Full<V>, window, cx| {
            // However else somebody made it smaller again.
            let is_full = window.is_fullscreen();
            if this.has_been && !is_full {
                cx.emit(DismissEvent);
            }
            this.has_been |= is_full;
        })
        .detach();
        // Whichever way it goes.
        cx.on_release_in(window, |this: &mut Full<V>, window, cx| {
            if window.is_fullscreen() && !this.was_full {
                window.toggle_fullscreen();
            }
            this.fills.update(cx, |fills, cx| {
                fills.set_full(false, cx);
            });
        })
        .detach();
        Full { fills: fills.clone(), focus: cx.focus_handle(), was_full, has_been: was_full }
    });
    if !was_full {
        window.toggle_fullscreen();
    }
    frame::open_over(view, window, cx);
    // Its message has room for it until it's back.
    window.defer(cx, move |_, cx| {
        fills.update(cx, |fills, cx| {
            fills.set_full(true, cx);
        });
    });
}

impl<V: Fills> EventEmitter<DismissEvent> for Full<V> {}

impl<V: Fills> Focusable for Full<V> {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.fills.focus_handle(cx)
    }
}

impl<V: Fills> Over for Full<V> {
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

impl<V: Fills> Render for Full<V> {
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
            .child(self.fills.clone())
    }
}
