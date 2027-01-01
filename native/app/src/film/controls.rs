//! The bar along it, play and pause, how loud it is (the same for every video, and kept), the time, saving, and full screen.

use std::fmt::Display;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Context, DispatchPhase, Div, ElementId, Entity, FocusHandle,
    FontWeight, Hitbox, HitboxBehavior, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Role, Stateful, Window, canvas, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use voicaw_client::settings::Loudness;
use voicaw_client::theme::Colour;
use voicaw_video::Status;

use super::{Bar, Film, PopOut, STEP, Spot, Where};
use crate::assets::icon;
use crate::button::own_focus;
use crate::full::Leave;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{Moves, colour, falls, icon, moving, text, tip, under_pointer};
use crate::voice::{clock, tabular};

/// While it's dragged along, how often the video follows.
const FOLLOWS: Duration = Duration::from_millis(200);
/// The dot at the end of either bar.
const DOT: f32 = 12.;
/// How wide the one for how loud it is gets.
const LOUD: f32 = 64.;
/// What an arrow key changes that by.
const LOUDER: f32 = 0.05;
/// Narrower than this there's no room for how long it is.
const NARROW: f32 = 260.;

/// CSS's `ease`.
const fn within(ms: u64) -> Moves {
    Moves { lasts: Duration::from_millis(ms), ease: [0.25, 0.1, 0.25, 1.] }
}

fn shows(is_shown: bool) -> f32 {
    if is_shown { 1. } else { 0. }
}

pub fn toggle_mute(cx: &mut App) {
    cx.change_settings(|settings| settings.video_loudness = settings.video_loudness.toggled());
}

pub fn set_loud(to: f32, cx: &mut App) {
    // As far as an arrow key goes, it stops there too.
    let to = ((to / LOUDER).round() * LOUDER).clamp(0., 1.);
    cx.change_settings(|settings| settings.video_loudness = Loudness::of(to));
}

/// It has the keyboard, and was reached with it.
fn is_reached(focus: &FocusHandle, window: &Window) -> bool {
    focus.is_focused(window) && window.last_input_was_keyboard()
}

impl Film {
    /// None while nothing of them is to be seen.
    pub(super) fn controls(
        &mut self,
        status: &Status,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_shown = self.has_controls(status);
        let lasts = within(if is_shown { 150 } else { 200 });
        let seen = moving("controls-seen", shows(is_shown), lasts, window, cx);
        if seen == 0. && !is_shown {
            return None;
        }
        let (above, beside, below) = if self.is_full { (40., 16., 10.) } else { (24., 8., 4.) };
        let shade = |from: f32, to: f32| {
            linear_gradient(
                0.,
                linear_color_stop(gpui::black().opacity(from), 0.),
                linear_color_stop(gpui::black().opacity(to), 1.),
            )
        };
        let (_, radius) = self.radius();
        let low = div().absolute().bottom_0().left_0().w_full().h(relative(0.6));
        let high = div().absolute().top_0().left_0().w_full().h(relative(0.4));
        let row = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(self.play(status, window, cx))
            .child(self.loud(window, cx))
            .child(self.time(status, cx))
            .child(div().flex_1())
            // Elsewhere it's only played.
            .when(self.spot == Spot::Message, |it| {
                it.children(self.save_button(Where::Row, window, cx)).child(Self::out(window, cx))
            })
            .child(self.full(window, cx));
        let controls = div()
            .id("controls")
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .pt(px(above))
            .px(px(beside))
            .pb(px(below))
            .flex()
            .flex_col()
            .opacity(seen)
            // Beside its buttons nothing's paused.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(low.rounded_b(radius).bg(shade(0.75, 0.35)))
            .child(high.bg(shade(0.35, 0.)))
            .child(self.along(status, window, cx))
            .child(row);
        Some(controls.into_any_element())
    }

    fn play(&self, status: &Status, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (path, label, hint) = match status.playing {
            true => (icon::PAUSE, "media.video.pause", "media.video.pauseTitle"),
            false => (icon::PLAY, "media.video.play", "media.video.playTitle"),
        };
        tool("play-video", path, (label, hint), window, cx).on_click(cx.listener(
            |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.toggle(window, cx);
            },
        ))
    }

    fn out(window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let words = ("media.video.popOut", "media.video.popOut");
        tool("pop-out", icon::ARROW_UP_RIGHT_FROM_SQUARE, words, window, cx).on_click(cx.listener(
            |_, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(Leave);
                cx.emit(PopOut);
            },
        ))
    }

    fn full(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (path, label, hint) = match self.is_full {
            true => {
                (icon::COMPRESS, "media.video.exitFullScreen", "media.video.exitFullScreenTitle")
            }
            false => (icon::EXPAND, "media.video.fullScreen", "media.video.fullScreenTitle"),
        };
        tool("full-screen", path, (label, hint), window, cx).on_click(cx.listener(
            |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.toggle_full(window, cx);
            },
        ))
    }

    fn time(&self, status: &Status, cx: &App) -> Div {
        let has_room = self.place.get().size.width > px(NARROW);
        let all = format!(" / {}", clock(self.length(cx)));
        div()
            .px(px(6.))
            .flex()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .font_features(tabular())
            .whitespace_nowrap()
            .child(text(clock(status.at.as_secs_f64())))
            .when(has_room, |it| it.child(div().opacity(0.7).child(text(all))))
    }

    /// The button that makes it silent, and beside it how loud it is, while the pointer or the keyboard is there.
    fn loud(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let now = cx.settings().video_loudness;
        let heard = now.heard();
        let path = match heard {
            0. => icon::VOLUME_XMARK,
            it if it < 0.5 => icon::VOLUME_LOW,
            _ => icon::VOLUME_HIGH,
        };
        let words = match now.is_muted {
            true => ("common.unmute", "media.video.unmuteTitle"),
            false => ("common.mute", "media.video.muteTitle"),
        };
        let mute = tool("mute-video", path, words, window, cx).on_click(cx.listener(
            |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                toggle_mute(cx);
                this.poke(window, cx);
            },
        ));
        let within_it = own_focus("loud-within".into(), window, cx);
        let focus = own_focus("loud".into(), window, cx).tab_stop(true);
        let is_open = self.is_over_volume
            || self.held == Some(Bar::Volume)
            || within_it.contains_focused(window, cx);
        let open = moving("loud-open", shows(is_open), within(150), window, cx);
        let line = |shade: f32| div().h(px(4.)).rounded(px(2.)).bg(gpui::white().opacity(shade));
        // The dot stays within it.
        let dot = div()
            .absolute()
            .top(px(-(DOT - 4.) / 2.))
            .left(px((LOUD * open - DOT).max(0.) * heard))
            .size(px(DOT))
            .rounded_full()
            .bg(gpui::white());
        let slider = div()
            .id("loud")
            .named("video-loudness")
            .role(Role::Slider)
            .aria_label(cx.t("media.video.volume"))
            .aria_numeric_value(heard.into())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(1.)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .w(px(LOUD * open))
            .ml(px(2. * open))
            .mr(px(6. * open))
            .h(px(16.))
            .flex()
            .items_center()
            .opacity(open)
            .cursor_pointer()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let to = match event.keystroke.key.as_str() {
                    "left" | "down" => heard - LOUDER,
                    "right" | "up" => heard + LOUDER,
                    "home" => 0.,
                    "end" => 1.,
                    _ => return,
                };
                cx.stop_propagation();
                set_loud(to, cx);
                this.poke(window, cx);
            }))
            .when(open > 0., |it| {
                it.child(
                    div()
                        .relative()
                        .w_full()
                        .child(line(0.3).w_full())
                        .child(line(1.).absolute().top_0().left_0().w(relative(heard)))
                        .child(dot),
                )
                .child(hold(cx.entity(), Bar::Volume, &focus))
            })
            .when(is_reached(&focus, window), |it| it.child(outline(3., cx)));
        div()
            .id("loud-within")
            .track_focus(&within_it)
            .flex()
            .items_center()
            .on_hover(cx.listener(|this, is_over, _, cx| {
                this.is_over_volume = *is_over;
                cx.notify();
            }))
            .child(mute)
            .child(slider)
    }

    /// What's here of it, what's been played, and where it is.
    fn along(&self, status: &Status, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let length = self.length(cx);
        let part = match self.dragged {
            Some(part) => part,
            None if length > 0. => (status.at.as_secs_f64() / length).min(1.) as f32,
            None => 0.,
        };
        let at = match self.dragged {
            Some(part) => f64::from(part) * length,
            None => status.at.as_secs_f64(),
        };
        let accent = colour(cx.colours().accent);
        let focus = own_focus("along".into(), window, cx).tab_stop(true);
        let is_reached = is_reached(&focus, window);
        let is_near = self.pointed.is_some() || self.held == Some(Bar::Seek) || is_reached;
        let near = moving("along-near", shows(is_near), within(100), window, cx);
        let line = |from: f32, wide: f32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(from))
                .w(relative(wide))
                .rounded(px(2.))
        };
        let here = self.video.read(cx).here();
        let here =
            here.into_iter().map(|(from, to)| line(from, to - from).bg(gpui::white().opacity(0.4)));
        let side = DOT * near;
        let dot = div()
            .absolute()
            .top(relative(0.5))
            .left(relative(part))
            .mt(px(-side / 2.))
            .ml(px(-side / 2.))
            .size(px(side))
            .rounded_full()
            .bg(gpui::white())
            .when(!is_reached, |it| it.shadow(vec![falls(Colour(0x0000_0080), 0., 4.)]))
            .when(is_reached, |it| it.child(outline(DOT / 2., cx)));
        let track = div()
            .relative()
            .flex_1()
            .h(px(4. + 2. * near))
            .rounded(px(2.))
            .bg(gpui::white().opacity(0.25))
            .children(here)
            .child(line(0., part).bg(accent))
            .child(dot);
        let times: [(&str, &dyn Display); 2] = [("time", &clock(at)), ("duration", &clock(length))];
        let hint = self.pointed.filter(|_| length > 0.).map(|part| {
            let label = div()
                .flex_none()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .bg(gpui::black().opacity(0.85))
                .text_size(px(11.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular())
                .whitespace_nowrap()
                .child(text(clock(f64::from(part) * length)));
            // Its middle is over the pointer.
            let place = div().absolute().bottom(px(18.)).left(relative(part)).w_0();
            place.flex().justify_center().child(label)
        });
        div()
            .id("along")
            .named("video-along")
            .role(Role::Slider)
            .aria_label(cx.t("media.video.seek"))
            .aria_value(cx.t_with("media.video.timeOf", &times))
            .aria_numeric_value(at.round())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(length.round())
            .track_focus(&focus)
            .relative()
            .h(px(16.))
            .mx(px(6.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "left" | "down" => this.step(-STEP, cx),
                    "right" | "up" => this.step(STEP, cx),
                    "home" => this.seek(0., cx),
                    "end" => this.seek(this.length(cx), cx),
                    _ => return,
                }
                cx.stop_propagation();
                this.poke(window, cx);
            }))
            .child(track)
            .children(hint)
            .child(hold(cx.entity(), Bar::Seek, &focus))
    }

    fn pull(&mut self, bar: Bar, to: f32, is_new: bool, cx: &mut Context<Self>) {
        self.held = Some(bar);
        match bar {
            Bar::Volume => set_loud(to, cx),
            Bar::Seek if self.length(cx) > 0. => {
                self.dragged = Some(to);
                if is_new || self.sought.elapsed() > FOLLOWS {
                    self.sought = Instant::now();
                    self.seek(f64::from(to) * self.length(cx), cx);
                }
            }
            Bar::Seek => {}
        }
        cx.notify();
    }

    fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.held = None;
        if let Some(to) = self.dragged.take() {
            self.seek(f64::from(to) * self.length(cx), cx);
        }
        self.poke(window, cx);
    }
}

fn outline(radius: f32, cx: &App) -> Div {
    let line = div().absolute().inset(px(-2.)).rounded(px(radius + 2.));
    line.border_2().border_color(colour(cx.colours().accent))
}

fn tool(
    id: &'static str,
    path: &'static str,
    (label, hint): (&'static str, &'static str),
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(ElementId::from(id), window, cx).tab_stop(true);
    let is_reached = is_reached(&focus, window);
    let lit = gpui::white().opacity(0.15);
    div()
        .id(id)
        .named(id)
        .role(Role::Button)
        .aria_label(cx.t(label))
        .tooltip(tip(cx.t(hint)))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .opacity(0.9)
        .when(is_reached, |it| it.opacity(1.).bg(lit))
        .hover(|it| it.opacity(1.).bg(lit))
        .child(under_pointer())
        .child(icon(path).h(px(15.)).w(px(15. * icon::wide(path))).text_color(gpui::white()))
}

/// Where one of the bars is pressed it goes to, and on from there while it's held, wherever the pointer is by then.
fn hold(film: Entity<Film>, bar: Bar, focus: &FocusHandle) -> impl IntoElement + use<> {
    let focus = focus.clone();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, area, window, _| listen(&film, bar, focus, area, window),
    )
    .absolute()
    .inset_0()
}

fn listen(film: &Entity<Film>, bar: Bar, focus: FocusHandle, area: Hitbox, window: &mut Window) {
    let bounds = area.bounds;
    // How far its dot's middle stays from the ends.
    let end = if bar == Bar::Volume { DOT / 2. } else { 0. };
    let part = move |x: gpui::Pixels| {
        let wide = f32::from(bounds.size.width) - 2. * end;
        ((f32::from(x - bounds.left()) - end) / wide.max(1.)).clamp(0., 1.)
    };
    let pressed = film.clone();
    let on = area.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        let is_it = event.button == MouseButton::Left && on.is_hovered(window);
        if phase == DispatchPhase::Bubble && is_it {
            window.prevent_default();
            cx.stop_propagation();
            window.focus(&focus, cx);
            pressed.update(cx, |film, cx| film.pull(bar, part(event.position.x), true, cx));
        }
    });
    let moved = film.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let to = part(event.position.x);
        moved.update(cx, |film, cx| {
            let pointed = area.is_hovered(window).then_some(to);
            if bar == Bar::Seek && film.pointed != pointed {
                film.pointed = pointed;
                cx.notify();
            }
            if film.held == Some(bar) {
                film.pull(bar, to, false, cx);
            }
        });
    });
    let let_go = film.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        let is_held = event.button == MouseButton::Left && let_go.read(cx).held == Some(bar);
        if phase == DispatchPhase::Capture && is_held {
            let_go.update(cx, |film, cx| film.let_go(window, cx));
        }
    });
}
