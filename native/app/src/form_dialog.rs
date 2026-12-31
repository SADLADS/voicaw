//! A dialog with something to fill in: Cancel, and a button that does it. It closes once it's done, or says why it isn't.

use gpui::{
    AnyElement, App, Context, DismissEvent, Div, EventEmitter, FocusHandle, Focusable, Render,
    ScrollHandle, SharedString, Task, Window, div, prelude::*, px, relative,
};

use crate::button::{Button, Kind, Size};
use crate::dialog::{self, Dialog, actions, body};
use crate::look::Looks;
use crate::menu::Picked;
use crate::ui::{TEXT, colour, text, trouble};

/// What's to be filled in, and what's done with it.
pub trait Form: Sized + 'static {
    /// On the button. `is_busy`: it's being done.
    fn button(&self, is_busy: bool, cx: &App) -> SharedString;
    fn is_ready(&self, cx: &App) -> bool;
    /// Whether it can be done as it's filled in. If not, `parts` say why.
    fn check(&mut self, _: &App) -> bool {
        true
    }
    /// What has the keyboard first.
    fn first(&self, _: &App) -> Option<FocusHandle> {
        None
    }
    fn parts(
        &self,
        is_busy: bool,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Vec<AnyElement>;
    fn act(&mut self, cx: &mut App) -> Picked;
    /// Another button, at the other end of the row.
    fn other(&self, _is_busy: bool, _: &mut Context<FormDialog<Self>>) -> Option<Button> {
        None
    }
    /// At the most.
    fn width(&self) -> f32 {
        dialog::WIDTH
    }
    /// In the place of all the buttons.
    fn instead(&self, _is_busy: bool, _: &mut Context<FormDialog<Self>>) -> Vec<AnyElement> {
        Vec::new()
    }
}

pub struct FormDialog<F> {
    pub form: F,
    acting: Option<Task<()>>,
    pub trouble: Option<SharedString>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl<F: Form> EventEmitter<DismissEvent> for FormDialog<F> {}

impl<F: Form> Focusable for FormDialog<F> {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.form.first(cx).unwrap_or_else(|| self.focus.clone())
    }
}

impl<F: Form> FormDialog<F> {
    pub fn act(&mut self, cx: &mut Context<Self>) {
        if self.acting.is_some() || !self.form.is_ready(cx) {
            return;
        }
        self.trouble = None;
        if !self.form.check(cx) {
            return cx.notify();
        }
        let acting = self.form.act(cx);
        self.wait_for(acting, cx);
    }

    /// Closes once that's done, or says why it isn't.
    pub fn wait_for(&mut self, acting: Picked, cx: &mut Context<Self>) {
        self.trouble = None;
        self.acting = Some(cx.spawn(async move |this, cx| {
            let done = acting.await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.acting = None;
                match done {
                    Ok(()) => cx.emit(DismissEvent),
                    Err(why) => this.trouble = Some(why),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl<F: Form> Render for FormDialog<F> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_busy = self.acting.is_some();
        let cancel = Button::new("cancel", cx.t("common.cancel"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("cancel")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let act = Button::new("confirm", self.form.button(is_busy, cx))
            .size(Size::Small)
            .called("confirm")
            .disabled(is_busy || !self.form.is_ready(cx))
            .on_press(cx.listener(|this, _, _, cx| this.act(cx)));
        let other = self.form.other(is_busy, cx).map(|other| div().mr_auto().child(other));
        let instead = self.form.instead(is_busy, cx);
        let buttons = match instead.is_empty() {
            true => actions(cx).children(other).child(cancel).child(act),
            false => actions(cx).children(instead),
        };
        let parts = self.form.parts(is_busy, window, cx);
        let trouble = self.trouble.clone().map(|why| trouble(why, cx));
        let inside = div().flex().flex_col().gap(px(10.)).children(parts).children(trouble);
        div()
            .track_focus(&self.focus)
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(body(&self.scroll, [inside.into_any_element()], window, cx))
            .child(buttons)
    }
}

/// Opens one. `make`: what changes in the entities it has should be observed in there, for it to be drawn again.
pub fn fill_in<F: Form>(
    title: SharedString,
    make: impl FnOnce(&mut Window, &mut Context<FormDialog<F>>) -> F,
    window: &mut Window,
    cx: &mut App,
) {
    let inside = cx.new(|cx| FormDialog {
        form: make(window, cx),
        acting: None,
        trouble: None,
        scroll: ScrollHandle::new(),
        focus: cx.focus_handle(),
    });
    let of = inside.clone();
    let width = move |cx: &App| of.read(cx).form.width();
    let dialog = cx.new(|cx| Dialog::new(title, inside, cx).width_by(width));
    dialog::open(dialog, window, cx);
}

/// Something small that's said in one (`.vc-hint`).
pub fn hint(words: SharedString, cx: &App) -> AnyElement {
    small(words, cx).my(px(4.)).into_any_element()
}

pub fn small(words: SharedString, cx: &App) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(19.5))
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words))
}
