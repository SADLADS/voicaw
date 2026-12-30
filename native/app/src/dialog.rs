//! Dialogs, in the middle of the window over a darkened page (`guild/Modal.jsx`), and asking before something's
//! done (`guild/ConfirmDialog.jsx`). The window's [`Frame`](crate::frame::Frame) draws those that are open, the
//! last one on top.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, Context, DismissEvent, Div, Entity,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, Render, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Task, Window, div, prelude::*, px, relative, rgba,
};
use voicaw_client::theme::{DURATION_BASE, DURATION_SLOW};

use crate::button::{self, Button, Kind, Size};
use crate::look::Looks;
use crate::menu::Picked;
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::ui::{colour, ease_out, lifted, text, trouble};

/// How near the window's edges it comes.
const MARGIN: f32 = 16.;
const WIDTH: f32 = 460.;
const RADIUS: f32 = 16.;
const PLAIN_RADIUS: f32 = 10.;

type Instead = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

pub struct Dialog {
    title: SharedString,
    content: AnyView,
    width: f32,
    /// Only its content, which has a title and a way to close it.
    is_plain: bool,
    /// Its own: it has the keyboard when nothing in it does.
    pub(crate) focus: FocusHandle,
    /// What has the keyboard first.
    first: FocusHandle,
    /// Something of its own closes instead, and it stays.
    instead: Option<Instead>,
    _closes: Subscription,
}

impl EventEmitter<DismissEvent> for Dialog {}

impl Focusable for Dialog {
    /// What has the keyboard when it opens.
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.first.clone()
    }
}

impl Dialog {
    /// `content` is a [`body`], and the [`actions`] if there are any. It closes the dialog by emitting
    /// `DismissEvent`, and says what has the keyboard first.
    pub fn new<V: Render + Focusable + EventEmitter<DismissEvent>>(
        title: impl Into<SharedString>,
        content: Entity<V>,
        cx: &mut Context<Self>,
    ) -> Self {
        let closes = cx.subscribe(&content, |_, _, _: &DismissEvent, cx| cx.emit(DismissEvent));
        Self {
            title: title.into(),
            first: content.focus_handle(cx),
            content: content.into(),
            width: WIDTH,
            is_plain: false,
            focus: cx.focus_handle(),
            instead: None,
            _closes: closes,
        }
    }

    /// At the most.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Without the title and the × over what's in it, which has its own.
    pub fn plain(mut self) -> Self {
        self.is_plain = true;
        self
    }

    /// `closes`: says whether something else was closed when this would have been, with Escape, a press beside it or its ×.
    pub fn unless(mut self, closes: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.instead = Some(Rc::new(closes));
        self
    }

    fn dismiss(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.instead.clone().is_some_and(|closes| closes(window, cx)) {
            cx.emit(DismissEvent);
        }
    }

    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    fn on_key(&mut self, key: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match key.keystroke.key.as_str() {
            "escape" => self.dismiss(window, cx),
            "tab" => self.step(key.keystroke.modifiers.shift, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// To the next thing in it, and round its end: not on into the page behind.
    fn step(&self, is_back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let from = window.focused(cx);
        let mut first_outside = None;
        loop {
            if is_back {
                window.focus_prev(cx)
            } else {
                window.focus_next(cx)
            }
            let now = window.focused(cx);
            if now.is_none() || now == from || self.has_keyboard(window, cx) {
                return;
            }
            // Round the whole window, and nothing in here.
            if now == first_outside {
                return window.focus(&self.focus, cx);
            }
            first_outside = first_outside.or(now);
        }
    }
}

/// What's in a dialog, which scrolls if it's too much.
pub fn body(
    scroll: &ScrollHandle,
    inside: impl IntoIterator<Item = AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let content = div().id("inside").pt(px(8.)).px(px(24.)).pb(px(20.)).children(inside);
    scrolls("dialog-body", scroll, Bar::Page, content, window, cx)
}

/// The buttons at the bottom of one.
pub fn actions(cx: &App) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .py(px(14.))
        .px(px(20.))
        .rounded_b(px(RADIUS - 1.))
        .bg(colour(cx.colours().bg_subtle))
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = cx.listener(|this, _, window, cx| this.dismiss(window, cx));
        let close = button::close("dialog-close", cx.t("common.close"), 32., close, window, cx);
        let colours = cx.colours();
        let title = div()
            .min_w_0()
            .text_size(px(18.))
            .line_height(relative(1.2))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(text(self.title.clone()));
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .pt(px(20.))
            .pr(px(16.))
            .pb(px(4.))
            .pl(px(24.))
            .child(title)
            .child(close);
        let comes = |duration: f32| {
            Animation::new(Duration::from_secs_f32(duration / 1000.)).with_easing(ease_out)
        };
        let dialog = div()
            .id("dialog")
            .named("dialog")
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            // What's pressed in it isn't pressed behind it.
            .occlude()
            .w_full()
            .max_w(px(self.width))
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(if self.is_plain { PLAIN_RADIUS } else { RADIUS }))
            .when(!self.is_plain, |it| {
                it.border_1().border_color(colour(colours.border_dark)).shadow(lifted(colours))
            })
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .children((!self.is_plain).then_some(header))
            .child(self.content.clone())
            .with_animation("dialog-comes", comes(DURATION_SLOW), |it, done| it.opacity(done));
        div()
            .id("behind-dialog")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p(px(MARGIN))
            .bg(rgba(0x0000_0099))
            .on_any_mouse_down(cx.listener(|this, _, window, cx| this.dismiss(window, cx)))
            .child(dialog)
            .with_animation("dark-comes", comes(DURATION_BASE), |it, done| it.opacity(done))
    }
}

/// Opens one over what's there.
pub fn open(dialog: Entity<Dialog>, window: &mut Window, cx: &mut App) {
    if let Some(Some(frame)) = window.root::<crate::frame::Frame>() {
        // After the click that asked for it, which gives the keyboard to what was clicked.
        window.defer(cx, move |window, cx| {
            frame.update(cx, |frame, cx| frame.show_dialog(dialog, window, cx))
        });
    }
}

type Do = Rc<dyn Fn(&mut Window, &mut App) -> Picked>;

/// "Are you sure?"
pub struct Question {
    pub title: SharedString,
    pub message: SharedString,
    /// On the red button.
    pub confirm: SharedString,
    /// Under the message.
    pub more: Option<AnyView>,
    /// The red button has the keyboard, so Enter confirms.
    pub is_ready: bool,
}

impl Question {
    pub fn new(
        title: impl Into<SharedString>,
        message: impl Into<SharedString>,
        confirm: impl Into<SharedString>,
    ) -> Self {
        let (title, message, confirm) = (title.into(), message.into(), confirm.into());
        Self { title, message, confirm, more: None, is_ready: false }
    }

    pub fn more(mut self, more: AnyView) -> Self {
        self.more = Some(more);
        self
    }

    pub fn ready(mut self) -> Self {
        self.is_ready = true;
        self
    }
}

struct Asking {
    question: Question,
    does: Do,
    doing: Option<Task<()>>,
    trouble: Option<SharedString>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    confirm: FocusHandle,
}

impl EventEmitter<DismissEvent> for Asking {}

impl Focusable for Asking {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.question.is_ready { self.confirm.clone() } else { self.focus.clone() }
    }
}

impl Asking {
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.doing.is_some() {
            return;
        }
        self.trouble = None;
        let done = (self.does)(window, cx);
        self.doing = Some(cx.spawn(async move |asking, cx| {
            let done = done.await;
            // It may have been closed meanwhile.
            let _ = asking.update(cx, |asking, cx| {
                asking.doing = None;
                match done {
                    Ok(()) => cx.emit(DismissEvent),
                    Err(trouble) => {
                        asking.trouble = Some(trouble);
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }
}

impl Render for Asking {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = div()
            .mb(px(16.))
            .text_color(colour(cx.colours().fg_muted))
            .child(text(self.question.message.clone()));
        let cancel = Button::new("cancel", cx.t("common.cancel"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("cancel")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let confirm = Button::new("confirm", self.question.confirm.clone())
            .kind(Kind::Danger)
            .size(Size::Small)
            .called("confirm")
            .disabled(self.doing.is_some())
            .focus(&self.confirm)
            .on_press(cx.listener(|asking, _, window, cx| asking.confirm(window, cx)));
        let trouble = self.trouble.clone().map(|why| {
            trouble(why, cx)
                .mb(px(16.))
                .text_color(colour(cx.colours().fg_muted))
                .into_any_element()
        });
        let more = self.question.more.clone().map(IntoElement::into_any_element);
        let inside = [Some(message.into_any_element()), more, trouble].into_iter().flatten();
        div()
            .track_focus(&self.focus)
            .min_h_0()
            .flex()
            .flex_col()
            .child(body(&self.scroll, inside, window, cx))
            .child(actions(cx).child(cancel).child(confirm))
    }
}

/// Asks, and does it once it's confirmed: the dialog closes when it's done, or says why it isn't.
pub fn ask(
    question: Question,
    does: impl Fn(&mut Window, &mut App) -> Picked + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let title = question.title.clone();
    let asking = cx.new(|cx| Asking {
        question,
        does: Rc::new(does),
        doing: None,
        trouble: None,
        scroll: ScrollHandle::new(),
        focus: cx.focus_handle(),
        confirm: cx.focus_handle(),
    });
    let dialog = cx.new(|cx| Dialog::new(title, asking, cx));
    open(dialog, window, cx);
}
