//! What couldn't be loaded, in its place: a whole pane, or a list (`components/ErrorState.jsx`). Forms and dialogs
//! have [`trouble`](crate::ui::trouble).

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, Render, Role, SharedString, Subscription,
    Window, div, prelude::*, px, relative,
};
use voicaw_client::dates::Moment;
use voicaw_client::problem::{Problem, Sort};
use voicaw_client::theme::{RADIUS_MD, TEXT_LG, TEXT_MD, TEXT_SM, TEXT_XS};

use crate::assets::{code_font, icon};
use crate::button::{Button, Kind, Size};
use crate::clock::now;
use crate::connection::Connection;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, icon, text};

type Do = Rc<dyn Fn(&mut Window, &mut App)>;

enum Shape {
    Pane,
    List,
}

pub struct Failed {
    shape: Shape,
    title: Option<SharedString>,
    problem: Problem,
    /// With when it was.
    detail: Option<SharedString>,
    retry: Option<Do>,
    /// Instead of trying again.
    fix: Option<(SharedString, Do)>,
    shows_detail: bool,
    is_copied: bool,
    _back: Subscription,
}

impl Failed {
    /// In place of everything there would be. Those with a `retry` also try by themselves once the server's
    /// reached again, if it was for want of that.
    pub fn pane(problem: Problem, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(Shape::Pane, problem, window, cx)
    }

    /// In a list's place.
    pub fn list(problem: Problem, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(Shape::List, problem, window, cx)
    }

    fn new(shape: Shape, problem: Problem, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let connection = Connection::of(cx);
        let mut was_trouble = connection.read(cx).is_trouble();
        let follow = move |failed: &mut Self,
                           connection: Entity<Connection>,
                           window: &mut Window,
                           cx: &mut Context<Self>| {
            let is_trouble = connection.read(cx).is_trouble();
            let is_back = std::mem::replace(&mut was_trouble, is_trouble) && !is_trouble;
            if is_back
                && failed.problem.sort == Sort::Unreachable
                && let Some(retry) = failed.retry.clone()
            {
                // Once this is done with: it may well replace this one.
                window.defer(cx, move |window, cx| retry(window, cx));
            }
        };
        let (dates, now) = (cx.dates(), Moment::here(now()));
        let now = format!("{}, {}", dates.date(now), dates.time_with_seconds(now));
        Self {
            shape,
            title: None,
            detail: problem.detail.as_ref().map(|detail| format!("{detail} · {now}").into()),
            problem,
            retry: None,
            fix: None,
            shows_detail: false,
            is_copied: false,
            _back: cx.observe_in(&connection, window, follow),
        }
    }

    /// What failed: "Couldn't load your messages".
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn on_retry(mut self, retry: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.retry = Some(Rc::new(retry));
        self
    }

    /// Something else that puts it right.
    pub fn fix(
        mut self,
        label: impl Into<SharedString>,
        fix: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.fix = Some((label.into(), Rc::new(fix)));
        self
    }

    fn draw_pane(&self, cx: &Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let sort = self.problem.sort;
        let own_title = || self.title.clone().unwrap_or_else(|| cx.t("errors.titles.generic"));
        let (title, words, sign) = match sort {
            Sort::NoKeys => (cx.t("errors.noKeys.title"), cx.t("errors.noKeys.text"), icon::KEY),
            Sort::NotSaved => {
                (cx.t("errors.titles.offline"), self.problem.text.clone().into(), icon::WIFI)
            }
            Sort::Unreachable => (own_title(), self.problem.text.clone().into(), icon::WIFI),
            Sort::Broken => {
                (own_title(), self.problem.text.clone().into(), icon::TRIANGLE_EXCLAMATION)
            }
        };
        let (behind, front) = match sort {
            Sort::Broken => (colours.danger_soft, colours.danger_text),
            _ => (colours.bg_elevated, colours.fg_muted),
        };
        let can_retry = self.problem.can_retry || self.problem.detail.is_none();
        let button = |label: SharedString, press: Do| {
            Button::new("fix", label)
                .size(Size::Middle)
                .called("fix")
                .on_press(move |_, window, cx| press(window, cx))
        };
        let fix = match (&self.fix, &self.retry) {
            (Some((label, fix)), _) => Some(button(label.clone(), fix.clone())),
            (None, Some(retry)) if can_retry && sort != Sort::NoKeys => {
                Some(button(cx.t("errors.tryAgain"), retry.clone()).icon(icon::ROTATE_RIGHT))
            }
            _ => None,
        };
        let detail = self.detail.clone().filter(|_| sort != Sort::NoKeys);
        let more = detail.is_some().then(|| {
            let label =
                if self.shows_detail { cx.t("errors.hideDetails") } else { cx.t("errors.details") };
            Button::new("details", label)
                .kind(Kind::Quiet)
                .size(Size::Middle)
                .called("details")
                .on_press(cx.listener(|failed, _, _, cx| {
                    failed.shows_detail = !failed.shows_detail;
                    cx.notify();
                }))
        });
        let has_buttons = fix.is_some() || more.is_some();
        let sign = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(56.))
            .mb(px(10.))
            .rounded_full()
            .bg(colour(behind))
            .child(icon(sign).size(px(22.)).text_color(colour(front)));
        div()
            .id("failed")
            .role(Role::Alert)
            .aria_label(title.clone())
            .aria_description(words.clone())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .py(px(32.))
            .px(px(24.))
            .text_center()
            .child(sign)
            .child(
                div()
                    .text_size(px(TEXT_LG))
                    .line_height(relative(1.2))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(text(title)),
            )
            .child(
                div()
                    .max_w(px(340.))
                    .text_size(px(TEXT_MD))
                    .text_color(colour(colours.fg_muted))
                    .child(text(words)),
            )
            .when(has_buttons, |it| {
                let buttons = div().flex().flex_wrap().justify_center().gap(px(8.)).mt(px(14.));
                it.child(buttons.children(fix).children(more))
            })
            .children(
                detail.filter(|_| self.shows_detail).map(|detail| self.draw_detail(detail, cx)),
            )
            .into_any_element()
    }

    fn draw_detail(&self, detail: SharedString, cx: &Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let label = if self.is_copied { cx.t("common.copied") } else { cx.t("common.copy") };
        let words = detail.to_string();
        let copy = Button::new("copy", label).kind(Kind::Link).size(Size::Bare);
        let copy = copy.called("copy").on_press(cx.listener(move |failed, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(words.clone()));
            failed.is_copied = true;
            cx.notify();
        }));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .max_w_full()
            .mt(px(10.))
            .py(px(8.))
            .px(px(10.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_subtle))
            .text_color(colour(colours.fg_muted))
            .text_size(px(TEXT_XS))
            .text_left()
            .font_family(code_font(cx))
            .child(div().min_w_0().child(detail))
            .child(copy)
    }

    fn draw_list(&self, cx: &Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let title = self.title.clone().unwrap_or_else(|| cx.t("errors.titles.generic"));
        let words = SharedString::from(self.problem.text.clone());
        let retry = self.retry.clone().filter(|_| self.problem.can_retry).map(|retry| {
            let button = Button::new("fix", cx.t("errors.tryAgain"))
                .kind(Kind::Link)
                .size(Size::Bare)
                .called("fix-list")
                .on_press(move |_, window, cx| retry(window, cx));
            div()
                .flex()
                .mt(px(6.))
                .text_size(px(TEXT_SM))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(button)
        });
        let sign = icon(icon::TRIANGLE_EXCLAMATION)
            .size(px(TEXT_MD))
            .mt(px(3.))
            .text_color(colour(colours.danger_text));
        div()
            .id("failed-list")
            .role(Role::Alert)
            .aria_label(title.clone())
            .aria_description(words.clone())
            .flex()
            .items_start()
            .gap(px(10.))
            .m(px(8.))
            .py(px(10.))
            .px(px(12.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .text_size(px(TEXT_MD))
            .line_height(relative(1.4))
            .child(sign)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(text(title)))
                    .child(
                        div()
                            .mt(px(1.))
                            .text_color(colour(colours.fg_muted))
                            .text_size(px(TEXT_SM))
                            .child(text(words)),
                    )
                    .children(retry),
            )
            .into_any_element()
    }
}

impl Render for Failed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.shape {
            Shape::Pane => div().size_full().named("failed").child(self.draw_pane(cx)),
            Shape::List => div().w_full().named("failed-list").child(self.draw_list(cx)),
        }
    }
}
