//! Pictures by themselves, over all of the window (`ImageViewer.jsx`): those of one message, or the tray's.

mod stage;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Animation, AnimationExt, App, ClickEvent, Context, DismissEvent, Div, Entity, EventEmitter,
    FocusHandle, Focusable, FontWeight, KeyDownEvent, Render, Role, ScrollHandle, SharedString,
    Stateful, Window, div, linear_color_stop, linear_gradient, prelude::*, px, transparent_black,
    white,
};
use voicaw_client::zoom::STEP;

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::downloads;
use crate::frame::{self, Over, keep_inside};
use crate::look::Looks;
use crate::named::Named;
use crate::picture_menu;
use crate::pictures::{Gallery, Picture, PictureView, Shape, Shot};
use crate::scroll::{show_across, sideways};
use crate::ui::{colour, ease_out, icon, text, tip, under_pointer};
use stage::{Stage, Told};

/// Of the bar at the top without the line under the name, and with it.
const BAR: (f32, f32) = (52., 54.);
/// How high the row of small ones is, and each of those.
const STRIP: f32 = 76.;
const SMALL: f32 = 56.;
const COMES: std::time::Duration = std::time::Duration::from_millis(120);

pub struct Viewer {
    all: Arc<Gallery>,
    at: usize,
    /// Where in the web app their message is, if it's in a chat: see [`picture_menu`].
    place: Option<Rc<str>>,
    stage: Entity<Stage>,
    /// None for one by itself.
    small: Vec<Entity<PictureView>>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    close: FocusHandle,
}

impl EventEmitter<DismissEvent> for Viewer {}

impl Focusable for Viewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.close.clone()
    }
}

impl Over for Viewer {
    fn own_focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn is_page(&self) -> bool {
        true
    }
}

/// Opens it.
pub fn open(all: Arc<Gallery>, place: Option<Rc<str>>, window: &mut Window, cx: &mut App) {
    if all.at < all.shots.len() {
        let viewer = cx.new(|cx| Viewer::new(all, place, window, cx));
        frame::open_over(viewer, window, cx);
    }
}

impl Viewer {
    fn new(
        all: Arc<Gallery>,
        place: Option<Rc<str>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let small = |shot: &Arc<Shot>| {
            let source = shot.small.clone().unwrap_or_else(|| shot.source.clone());
            let of = Picture { source, size: None, name: shot.name.clone(), is_spoiler: false };
            cx.new(|cx| PictureView::new(of, Shape::Strip, cx))
        };
        let several = if all.shots.len() > 1 { all.shots.as_slice() } else { &[] };
        let small: Vec<_> = several.iter().map(small).collect();
        // What's behind them goes once they're there.
        small.iter().for_each(|it| cx.observe(it, |_, _, cx| cx.notify()).detach());
        let at = all.at;
        let stage = Self::stage(&all, at, window, cx);
        let (focus, close) = (cx.focus_handle(), cx.focus_handle());
        Self { all, at, place, stage, small, scroll: ScrollHandle::new(), focus, close }
    }

    fn stage(all: &Gallery, at: usize, window: &Window, cx: &mut Context<Self>) -> Entity<Stage> {
        let others = (at > 0, at + 1 < all.shots.len());
        let stage = cx.new(|cx| Stage::new(all.shots[at].clone(), others, cx));
        cx.observe(&stage, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&stage, window, |this, _, told: &Told, window, cx| match told {
            Told::Close => cx.emit(DismissEvent),
            Told::Step(by) => this.step(*by, window, cx),
            Told::Menu(at) => {
                picture_menu::show(this.shot(), this.place.clone(), *at, window, cx);
            }
        })
        .detach();
        stage
    }

    fn shot(&self) -> &Arc<Shot> {
        &self.all.shots[self.at]
    }

    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = self.at.checked_add_signed(by) {
            self.go(to, window, cx);
        }
    }

    fn go(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if to == self.at || to >= self.all.shots.len() {
            return;
        }
        self.at = to;
        self.stage = Self::stage(&self.all, to, window, cx);
        show_across(&self.scroll, to);
        cx.notify();
    }

    fn zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        self.stage.update(cx, |stage, cx| stage.zoom_by(by, cx));
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.stage.update(cx, Stage::reset);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let held = key.modifiers;
        if key.key == "tab" {
            keep_inside(&self.focus, held.shift, window, cx);
            return cx.stop_propagation();
        }
        if held.control || held.platform || held.alt {
            return;
        }
        match key.key.as_str() {
            "escape" => cx.emit(DismissEvent),
            "left" => self.step(-1, window, cx),
            "right" => self.step(1, window, cx),
            other => match key.key_char.as_deref().unwrap_or(other) {
                "+" | "=" => self.zoom(STEP, cx),
                "-" => self.zoom(1. / STEP, cx),
                "0" => self.reset(cx),
                _ => return,
            },
        }
        cx.stop_propagation();
    }

    fn details(&self, cx: &App) -> Vec<SharedString> {
        let several = !self.small.is_empty();
        let count = several.then(|| format!("{} / {}", self.at + 1, self.all.shots.len()).into());
        let size = self.shot().size.filter(|size| *size > 0);
        count.into_iter().chain(size.map(|size| downloads::in_words(size, cx))).collect()
    }

    fn bar(
        &self,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let name = self.shot().name.clone();
        let details = self.details(cx).into_iter().map(|it| div().child(text(it)));
        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("viewer-name")
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .tooltip(tip(name.clone()))
                    .child(text(name)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(colour(colours.fg_muted))
                    .children(details),
            );
        let stage = self.stage.read(cx);
        let (is_shown, percent) = (stage.is_shown(), stage.percent());
        let percent = percent.map(|it| cx.t_with("media.percent", &[("percent", &it)]));
        let sign = |path| Inside::Sign(path);
        let tools = [
            Tool::new("zoom-out", sign(icon::MAGNIFYING_GLASS_MINUS), "media.viewer.zoomOut")
                .says("media.viewer.zoomOutTitle"),
            Tool::new("zoom-reset", Inside::Words(percent), "media.viewer.fitToScreen")
                .says("media.viewer.fitToScreenTitle"),
            Tool::new("zoom-in", sign(icon::MAGNIFYING_GLASS_PLUS), "media.viewer.zoomIn")
                .says("media.viewer.zoomInTitle"),
            Tool::new("save-picture", sign(icon::DOWNLOAD), "common.save").disabled(!is_shown),
        ];
        let presses: [fn(&mut Self, &mut Context<Self>); 4] = [
            |this, cx| this.zoom(1. / STEP, cx),
            |this, cx| this.reset(cx),
            |this, cx| this.zoom(STEP, cx),
            |this, cx| picture_menu::save(this.shot(), cx).detach(),
        ];
        let mut buttons: Vec<_> = tools
            .into_iter()
            .zip(presses)
            .map(|(tool, press)| {
                let press = cx.listener(move |this, _: &ClickEvent, _, cx| press(this, cx));
                tool.draw(press, window, cx)
            })
            .collect();
        if let Some(link) = picture_menu::opens(self.shot(), self.place.as_deref()) {
            let sign = sign(icon::ARROW_UP_RIGHT_FROM_SQUARE);
            let tool = Tool::new("open-picture", sign, "media.viewer.openInNewTab");
            let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                crate::form::open_link(&link, cx);
            };
            buttons.push(tool.disabled(!is_shown).draw(open, window, cx));
        }
        let close = Tool::new("close-viewer", sign(icon::XMARK), "common.close");
        let close = close.says("media.viewer.closeTitle").focus(&self.close);
        let closes = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(DismissEvent));
        buttons.push(close.draw(closes, window, cx));
        div()
            .id("viewer-bar")
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(height))
            .occlude()
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(14.))
            .pr(px(8.))
            .bg(fades(true))
            .child(title)
            .child(div().flex_none().flex().items_center().gap(px(2.)).children(buttons))
    }

    /// The button over one side of the picture.
    fn side(&self, is_next: bool, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, path, label, says) = match is_next {
            false => (
                "previous-picture",
                icon::CHEVRON_LEFT,
                "media.viewer.previous",
                "media.viewer.previousTitle",
            ),
            true => {
                ("next-picture", icon::CHEVRON_RIGHT, "media.viewer.next", "media.viewer.nextTitle")
            }
        };
        let is_last = if is_next { self.at + 1 == self.all.shots.len() } else { self.at == 0 };
        let focus = own_focus(id.into(), window, cx).tab_stop(!is_last);
        let front = colour(cx.colours().fg);
        let step = if is_next { 1 } else { -1 };
        let press = cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.step(step, window, cx);
        });
        div()
            .id(id)
            .named(id)
            .role(Role::Button)
            .aria_label(cx.t(label))
            .tooltip(tip(cx.t(says)))
            .track_focus(&focus)
            .relative()
            .occlude()
            .size(px(44.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(white().opacity(0.14))
            .map(|it| match is_last {
                true => it.opacity(0.3),
                false => {
                    it.hover(|it| it.bg(white().opacity(0.26))).cursor_pointer().on_click(press)
                }
            })
            .child(icon(path).size(px(18.)).text_color(front))
            .children(ring(&focus, 22., 0., window, cx))
    }

    /// All of them, small.
    fn strip(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let small: Vec<_> = self.small.iter().cloned().enumerate().collect();
        let small = small.into_iter().map(|(at, view)| {
            let focus = own_focus(("thumbnail", at).into(), window, cx).tab_stop(true);
            let is_it = at == self.at;
            let values: [(&str, &dyn std::fmt::Display); 2] =
                [("number", &(at + 1)), ("name", &self.all.shots[at].name)];
            let edge = colour(if is_it { colours.fg } else { colours.bg_elevated });
            let inside = div()
                .size_full()
                .border_2()
                .border_color(edge)
                .rounded(px(8.))
                .overflow_hidden()
                .when(!view.read(cx).is_shown(), |it| it.bg(colour(colours.bg_elevated)))
                .child(view)
                .when(!is_it, |it| it.opacity(0.6).group_hover("small", |it| it.opacity(0.9)));
            div()
                .id(("thumbnail", at))
                .named_as(|| format!("thumbnail {}", at + 1))
                .group("small")
                .role(Role::Button)
                .aria_label(cx.t_with("media.viewer.thumbnail", &values))
                .aria_selected(is_it)
                .track_focus(&focus)
                .relative()
                .flex_none()
                .size(px(SMALL))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.go(at, window, cx);
                }))
                .child(under_pointer())
                .child(inside)
                .children(ring(&focus, 8., 0., window, cx))
        });
        let small: Vec<_> = small.collect();
        let row = div().id("small-pictures").min_w_full().flex().justify_center().gap(px(8.));
        let row = row.px(px(12.)).py(px(10.)).children(small);
        div()
            .id("strip")
            .role(Role::Group)
            .aria_label(cx.t("media.viewer.thumbnails"))
            .absolute()
            .bottom_0()
            .left_0()
            .w_full()
            .h(px(STRIP))
            .occlude()
            .bg(fades(false))
            .child(sideways("viewer-strip", &self.scroll, row, window, cx))
    }
}

/// Behind the bar at the top, and the row at the bottom.
fn fades(is_top: bool) -> gpui::Background {
    let dark = gpui::black().opacity(0.6);
    let (from, to) = if is_top { (dark, transparent_black()) } else { (transparent_black(), dark) };
    linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.))
}

enum Inside {
    Sign(&'static str),
    /// Nothing while it isn't known.
    Words(Option<SharedString>),
}

/// One of the buttons at the top.
struct Tool {
    id: &'static str,
    inside: Inside,
    label: &'static str,
    /// What the pointer's told, if it's something else.
    says: &'static str,
    is_disabled: bool,
    focus: Option<FocusHandle>,
}

impl Tool {
    fn new(id: &'static str, inside: Inside, label: &'static str) -> Self {
        Self { id, inside, label, says: label, is_disabled: false, focus: None }
    }

    fn says(mut self, says: &'static str) -> Self {
        self.says = says;
        self
    }

    fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    fn draw(
        self,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let focus = self.focus.unwrap_or_else(|| own_focus(self.id.into(), window, cx));
        let focus = focus.tab_stop(!self.is_disabled);
        let front = colour(cx.colours().fg);
        let is_reached = focus.is_focused(window) && window.last_input_was_keyboard();
        let is_wide = matches!(self.inside, Inside::Words(_));
        let inside = match self.inside {
            Inside::Sign(path) => {
                icon(path).size(px(17. * icon::wide(path))).text_color(front).into_any_element()
            }
            Inside::Words(words) => {
                div().text_size(px(13.)).children(words.map(text)).into_any_element()
            }
        };
        div()
            .id(self.id)
            .named(self.id)
            .role(Role::Button)
            .aria_label(cx.t(self.label))
            .tooltip(tip(cx.t(self.says)))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .min_w(px(if is_wide { 56. } else { 40. }))
            .h(px(40.))
            .px(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .when(is_reached, |it| it.bg(white().opacity(0.12)))
            .map(|it| match self.is_disabled {
                true => it.opacity(0.4),
                false => {
                    it.hover(|it| it.bg(white().opacity(0.12))).cursor_pointer().on_click(press)
                }
            })
            .child(inside)
            .children(ring(&focus, 8., 0., window, cx))
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = if self.details(cx).is_empty() { BAR.0 } else { BAR.1 };
        let several = !self.small.is_empty();
        let strip = if several { STRIP } else { 0. };
        let stage = div().absolute().top(px(bar)).bottom(px(strip)).left_0().w_full();
        let sides = several.then(|| {
            // Halfway down the picture's room, and only as high as they are.
            let place = || stage_side(bar, strip);
            let (previous, next) = (self.side(false, window, cx), self.side(true, window, cx));
            [place().left(px(12.)).child(previous), place().right(px(12.)).child(next)]
        });
        div()
            .id("viewer")
            .named("viewer")
            .role(Role::Dialog)
            .aria_label(self.shot().name.clone())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .absolute()
            .inset_0()
            .occlude()
            .overflow_hidden()
            .bg(gpui::black().opacity(0.92))
            .text_color(colour(cx.colours().fg))
            // It goes on under the bar and the row when it's large.
            .child(stage.child(self.stage.clone()))
            .children(sides.into_iter().flatten())
            .child(self.bar(bar, window, cx))
            .children(several.then(|| self.strip(window, cx)))
            .with_animation(
                "viewer-comes",
                Animation::new(COMES).with_easing(ease_out),
                |it, done| it.opacity(done),
            )
    }
}

/// A place for a button beside the picture.
fn stage_side(bar: f32, strip: f32) -> Div {
    div().absolute().top(px(bar)).bottom(px(strip)).w(px(44.)).flex().items_center()
}
