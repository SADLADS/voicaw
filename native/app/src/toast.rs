//! What failed out of view (pinning, a setting saved from a menu), said over the window for a few seconds
//! (`services/toasts.js`, `components/Toasts.jsx`).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, AppContext, Context, Entity, Global, Render, Role, SharedString,
    Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::problem::{Problem, Sort};
use voicaw_client::theme::{DURATION_SLOW, RADIUS_LG, TEXT_MD, TEXT_SM};

use crate::assets::icon;
use crate::button::{self, Button, Kind, Size};
use crate::connection::Connection;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, ease_out, falls, icon, text};

const MOST: usize = 3;
const STAYS: Duration = Duration::from_secs(6);
/// There's something to press.
const STAYS_WITH_RETRY: Duration = Duration::from_secs(10);
/// Over the message box.
const ABOVE: f32 = 92.;

type Do = Rc<dyn Fn(&mut Window, &mut App)>;

struct Toast {
    id: usize,
    title: SharedString,
    text: SharedString,
    retry: Option<Do>,
    _goes: Task<()>,
}

#[derive(Default)]
pub struct Toasts {
    shown: Vec<Toast>,
    next: usize,
}

struct Shared(Entity<Toasts>);
impl Global for Shared {}

impl Toasts {
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(Shared(toasts)) = cx.try_global() {
            return toasts.clone();
        }
        let toasts = cx.new(|_| Self::default());
        cx.set_global(Shared(toasts.clone()));
        toasts
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    fn add(
        &mut self,
        title: SharedString,
        text: SharedString,
        retry: Option<Do>,
        cx: &mut Context<Self>,
    ) {
        let id = self.next;
        self.next += 1;
        let stays = if retry.is_some() { STAYS_WITH_RETRY } else { STAYS };
        let goes = cx.spawn(async move |toasts, cx| {
            cx.background_executor().timer(stays).await;
            let _ = toasts.update(cx, |toasts, cx| toasts.close(id, cx));
        });
        // The oldest goes first.
        if self.shown.len() == MOST {
            self.shown.remove(0);
        }
        self.shown.push(Toast { id, title, text, retry, _goes: goes });
        cx.notify();
    }

    fn close(&mut self, id: usize, cx: &mut Context<Self>) {
        self.shown.retain(|toast| toast.id != id);
        cx.notify();
    }

    /// Logging out: they were somebody else's.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.shown.clear();
        cx.notify();
    }
}

/// `title`: what didn't happen. Not if it was for want of the server, while the strip says so already.
pub fn error(title: impl Into<SharedString>, problem: Problem, cx: &mut App) {
    show(title.into(), problem, None, cx);
}

/// With a button that tries again, if that may help.
pub fn error_with_retry(
    title: impl Into<SharedString>,
    problem: Problem,
    retry: impl Fn(&mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    show(title.into(), problem, Some(Rc::new(retry)), cx);
}

fn show(title: SharedString, problem: Problem, retry: Option<Do>, cx: &mut App) {
    if problem.sort == Sort::Unreachable && Connection::of(cx).read(cx).is_trouble() {
        return;
    }
    let retry = retry.filter(|_| problem.can_retry);
    Toasts::of(cx).update(cx, |toasts, cx| toasts.add(title, problem.text.into(), retry, cx));
}

impl Toast {
    fn draw(&self, window: &mut Window, cx: &mut Context<Toasts>) -> impl IntoElement + use<> {
        let id = self.id;
        let close = cx.listener(move |toasts, _, _, cx| toasts.close(id, cx));
        let close =
            button::close(("toast-close", id), cx.t("common.close"), 22., close, window, cx);
        let retry = self.retry.clone().map(|retry| {
            Button::new(("toast-retry", id), cx.t("errors.tryAgain"))
                .kind(Kind::Raised)
                .size(Size::Little)
                .called("toast-retry")
                .on_press(cx.listener(move |toasts, _, window, cx| {
                    toasts.close(id, cx);
                    let retry = retry.clone();
                    window.defer(cx, move |window, cx| retry(window, cx));
                }))
        });
        let colours = cx.colours();
        let sign =
            icon(icon::TRIANGLE_EXCLAMATION).size(px(13.)).text_color(colour(colours.danger_text));
        let sign = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded_full()
            .bg(colour(colours.danger_soft))
            .child(sign);
        let words = div()
            .flex_1()
            .min_w_0()
            .line_height(relative(1.35))
            .child(div().font_weight(gpui::FontWeight::MEDIUM).child(text(self.title.clone())))
            .child(
                div()
                    .text_color(colour(colours.fg_muted))
                    .text_size(px(TEXT_SM))
                    .child(text(self.text.clone())),
            );
        div()
            .id(("toast", id))
            .named("toast")
            // Whoever's writing goes on writing: it's gone in a moment.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .role(Role::Status)
            .aria_label(self.title.clone())
            .aria_description(self.text.clone())
            .occlude()
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(10.))
            .pr(px(10.))
            .pl(px(12.))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.popup))
            .shadow(vec![falls(colours.popup_shadow, 10., 30.)])
            .text_color(colour(colours.fg))
            .text_size(px(TEXT_MD))
            .child(sign)
            .child(words)
            .children(retry)
            .child(close)
            .with_animation(
                ("toast-comes", id),
                Animation::new(Duration::from_secs_f32(DURATION_SLOW / 1000.))
                    .with_easing(ease_out),
                |it, done| it.opacity(done).top(px(8. * (1. - done))),
            )
    }
}

impl Render for Toasts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = std::mem::take(&mut self.shown);
        let drawn: Vec<_> = shown.iter().map(|toast| toast.draw(window, cx)).collect();
        self.shown = shown;
        div()
            .absolute()
            .bottom(px(ABOVE))
            .left_0()
            .right_0()
            .px(px(16.))
            .flex()
            .justify_center()
            .child(div().w_full().max_w(px(440.)).flex().flex_col().gap(px(8.)).children(drawn))
    }
}
