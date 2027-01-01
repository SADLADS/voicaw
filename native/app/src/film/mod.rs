//! A video that's played, with its controls (`VideoPlayer.jsx`, `VideoControls.jsx`): in its message, or over all of the
//! screen, in a corner or in a window of its own. It's the same one in each place, so nothing stops when it goes from one to the other.

mod away;
mod controls;
mod save;

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, ClickEvent, Context, Corners, Div, Entity,
    EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, KeyDownEvent, MouseMoveEvent,
    PathBuilder, Pixels, Point, Render, Role, SharedString, Stateful, Styled, Task, Window, canvas,
    div, linear_color_stop, linear_gradient, point, prelude::*, px,
};
use voicaw_client::attachment::Address;
use voicaw_video::{Failed, Status};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::downloads::{self, Downloads};
use crate::full::{self, Fills, Leave};
use crate::look::Looks;
use crate::named::Named;
use crate::own_window::OwnWindow;
use crate::pictures::PictureView;
use crate::ui::{colour, icon, placed, text, under_pointer};
use crate::video::{Changed, Opens, VideoView};

pub use away::{Away, Going, Origin};
pub use controls::{set_loud, toggle_mute};
pub use save::Where;

/// How far an arrow key goes, in seconds.
const STEP: f64 = 5.;
/// How long the controls stay once the pointer rests.
const STAYS: Duration = Duration::from_millis(2500);

/// What's being dragged along.
#[derive(Clone, Copy, PartialEq)]
enum Bar {
    Seek,
    Volume,
}

/// Where it's shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Message,
    Corner,
    Window,
}

/// It's to go into a window of its own.
pub struct PopOut;
impl EventEmitter<PopOut> for Film {}
impl EventEmitter<Leave> for Film {}

pub struct Film {
    video: Entity<VideoView>,
    name: SharedString,
    /// None if it isn't one that's saved from here.
    saves: Option<Arc<Address>>,
    /// In seconds, as its message says.
    length: Option<f64>,
    poster: Option<Entity<PictureView>>,
    radius: f32,
    has_started: bool,
    spot: Spot,
    is_full: bool,
    /// Somebody was just busy with it.
    is_active: bool,
    is_over: bool,
    is_over_volume: bool,
    /// Where the pointer was, as the toolkit also tells of it when only what's under it changes.
    pointer: Point<Pixels>,
    hides: Option<Task<()>>,
    held: Option<Bar>,
    /// How far along the pointer is, and where it's dragged to, from 0 to 1.
    pointed: Option<f32>,
    dragged: Option<f32>,
    sought: Instant,
    place: Rc<Cell<Bounds<Pixels>>>,
    /// What's told of saving it.
    saving: Option<downloads::Status>,
    focus: FocusHandle,
}

impl Film {
    pub fn new(
        opens: Opens,
        name: SharedString,
        poster: Option<Entity<PictureView>>,
        radius: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        let video = cx.new(|cx| VideoView::new(opens, cx));
        cx.subscribe(&video, |_, _, _: &Changed, cx| cx.notify()).detach();
        Self {
            video,
            name,
            saves: None,
            length: None,
            poster,
            radius,
            has_started: false,
            spot: Spot::Message,
            is_full: false,
            is_active: false,
            is_over: false,
            is_over_volume: false,
            pointer: Point::default(),
            hides: None,
            held: None,
            pointed: None,
            dragged: None,
            sought: Instant::now(),
            place: Rc::default(),
            saving: None,
            focus: cx.focus_handle(),
        }
    }

    /// One of the server's files, which can be saved.
    pub fn stored(&mut self, of: Arc<Address>, cx: &mut Context<Self>) {
        self.length = of.length;
        self.saving = downloads::status(&of, cx);
        self.saves = Some(of.clone());
        cx.observe_global::<Downloads>(move |this, cx| {
            let now = downloads::status(&of, cx);
            if this.saving != now {
                this.saving = now;
                cx.notify();
            }
        })
        .detach();
    }

    pub fn status(&self, cx: &App) -> Status {
        self.video.read(cx).status()
    }

    pub fn has_started(&self) -> bool {
        self.has_started
    }

    pub fn name(&self) -> &SharedString {
        &self.name
    }

    pub fn poster(&self) -> Option<&Entity<PictureView>> {
        self.poster.as_ref()
    }

    pub fn spot(&self) -> Spot {
        self.spot
    }

    /// Over all of the screen, wherever it's from.
    pub fn is_full(&self) -> bool {
        self.is_full
    }

    pub fn is_playing(&self, cx: &App) -> bool {
        let status = self.status(cx);
        status.playing && status.failed.is_none() && !status.ended
    }

    /// No other one was started since.
    fn is_the_one(&self, cx: &App) -> bool {
        VideoView::is_the_one(&self.video, cx)
    }

    /// Its width and height, once that's known.
    pub fn shape(&self, cx: &App) -> Option<(u32, u32)> {
        let size = self.status(cx).about.and_then(|about| about.picture)?;
        Some((size.width, size.height))
    }

    fn goes_to(&mut self, spot: Spot, cx: &mut Context<Self>) {
        self.spot = spot;
        self.is_full = false;
        // The pointer isn't on it there.
        (self.is_over, self.is_over_volume, self.is_active) = (false, false, false);
        (self.hides, self.held, self.pointed, self.dragged) = (None, None, None, None);
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.video.update(cx, VideoView::pause);
    }

    /// Of the whole of it, in seconds, or 0 while nobody knows.
    pub fn length(&self, cx: &App) -> f64 {
        let about = self.status(cx).about.and_then(|about| about.length);
        about.map(|length| length.as_secs_f64()).or(self.length).unwrap_or(0.)
    }

    /// How it begins, before anybody plays it.
    pub fn peek(&mut self, cx: &mut Context<Self>) {
        self.video.update(cx, |video, cx| video.peek(cx));
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let status = self.status(cx);
        if status.failed.is_some() {
            return;
        }
        if !std::mem::replace(&mut self.has_started, true) {
            // The button that was pressed goes.
            window.focus(&self.focus, cx);
        }
        self.video.update(cx, |video, cx| match status.playing {
            true => video.pause(cx),
            false => video.play(cx),
        });
        self.poke(window, cx);
    }

    /// `to`: in seconds.
    fn seek(&mut self, to: f64, cx: &mut Context<Self>) {
        let to = Duration::from_secs_f64(to.clamp(0., self.length(cx).max(0.)));
        self.video.update(cx, |video, cx| video.seek(to, cx));
    }

    fn step(&mut self, by: f64, cx: &mut Context<Self>) {
        self.seek(self.status(cx).at.as_secs_f64() + by, cx);
    }

    fn has_controls(&self, status: &Status) -> bool {
        let is_busy = self.is_active || self.held.is_some();
        self.has_started
            && status.failed.is_none()
            && (!status.playing || status.waiting || is_busy)
    }

    /// Its controls are there for a while.
    fn poke(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.is_active = true;
        self.hides = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(STAYS).await;
            let _ = this.update_in(cx, |this, window, cx| this.rest(window, cx));
        }));
        cx.notify();
    }

    fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_active = false;
        self.hides = None;
        cx.notify();
        if self.has_controls(&self.status(cx)) {
            return;
        }
        // One of them had the keyboard: its keys go on working.
        if self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        if self.is_over {
            hide_pointer();
        }
    }

    pub fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.modified() {
            return;
        }
        match key.key.as_str() {
            // Whichever button has the keyboard is pressed by it.
            "space" if !self.focus.is_focused(window) => return,
            "space" | "k" => self.toggle(window, cx),
            "left" if self.has_started => self.step(-STEP, cx),
            "right" if self.has_started => self.step(STEP, cx),
            "m" => controls::toggle_mute(cx),
            "f" => self.toggle_full(window, cx),
            _ => return,
        }
        cx.stop_propagation();
        self.poke(window, cx);
    }

    fn toggle_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Its buttons are others there.
        window.focus(&self.focus, cx);
        if self.spot == Spot::Window {
            return window.toggle_fullscreen();
        }
        full::toggle(cx.entity(), self.is_full, window, cx);
    }

    fn trouble(&self, failed: Failed, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_gone = failed == Failed::Stopped;
        let says = if is_gone { "media.video.loadFailed" } else { "native.videoCantPlay" };
        let again = is_gone.then(|| {
            answer("again", "media.video.retry", window, cx)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.has_started = true;
                    this.video.update(cx, |video, cx| video.play(cx));
                }))
                .child(icon(icon::ROTATE_RIGHT).size(px(13.)).text_color(gpui::white()))
                .child(text(cx.t("media.video.retry")))
        });
        let warns = colour(cx.colours().warning);
        div()
            .id("trouble")
            .role(Role::Alert)
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .p(px(12.))
            .map(|it| self.rounded(it))
            .bg(gpui::black().opacity(0.72))
            .text_size(px(14.))
            .text_center()
            .child(icon(icon::TRIANGLE_EXCLAMATION).size(px(22.)).text_color(warns))
            .child(text(cx.t(says)))
            .child(div().flex().gap(px(8.)).children(again).children(self.save_button(
                Where::Beside,
                window,
                cx,
            )))
            .into_any_element()
    }

    /// How round its corners are where it is, the upper and the lower ones.
    fn radius(&self) -> (Pixels, Pixels) {
        let round = px(self.radius);
        match self.spot {
            _ if self.is_full => (px(0.), px(0.)),
            Spot::Message => (round, round),
            // Its bar is above it.
            Spot::Corner => (px(0.), round),
            Spot::Window => (px(0.), px(0.)),
        }
    }

    fn rounded<E: Styled>(&self, it: E) -> E {
        let (upper, lower) = self.radius();
        it.rounded_t(upper).rounded_b(lower)
    }
}

/// A button over a darkened picture.
pub fn answer(
    id: &'static str,
    label: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    div()
        .id(id)
        .named(id)
        .role(Role::Button)
        .aria_label(cx.t(label))
        .track_focus(&focus)
        .relative()
        .h(px(32.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded(px(6.))
        .bg(gpui::white().opacity(0.15))
        .hover(|it| it.bg(gpui::white().opacity(0.25)))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(under_pointer())
        .children(ring(&focus, 6., 0., window, cx))
}

/// Until it's moved.
pub fn hide_pointer() {
    #[cfg(target_os = "linux")]
    gpui_platform_linux::hide_cursor_until_mouse_moves();
    #[cfg(windows)]
    voicaw_desktop::pointer::hide();
}

/// Without anything of it to be seen.
pub fn blank(radius: f32, cx: &App) -> Div {
    let colours = cx.colours();
    let shades = linear_gradient(
        135.,
        linear_color_stop(colour(colours.bg_elevated), 0.),
        linear_color_stop(colour(colours.bg_subtle), 1.),
    );
    div().absolute().inset_0().rounded(px(radius)).bg(shades)
}

/// Over all of it, with what's in it in the middle.
pub fn middle() -> Div {
    div().absolute().inset_0().flex().items_center().justify_center()
}

/// A ring, of which `part` is lit from `from` on, in turns from the top.
fn circle(side: f32, width: f32, from: f32, part: f32) -> Div {
    let faint = div().absolute().inset_0().rounded_full().border(px(width));
    let lit = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let shade: Hsla = gpui::white();
            let away = px((side - width) / 2.);
            let at = |turn: f32| {
                let (sin, cos) = (turn * TAU).sin_cos();
                bounds.center() + point(away * sin, -away * cos)
            };
            let mut line = PathBuilder::stroke(px(width));
            line.move_to(at(from));
            // In parts: one whole turn would begin where it ends.
            let parts = 4;
            for step in 1..=parts {
                let to = at(from + part.min(1.) * step as f32 / parts as f32);
                line.arc_to(point(away, away), px(0.), false, true, to);
            }
            if part > 0.
                && let Ok(line) = line.build()
            {
                window.paint_path(line, shade);
            }
        },
    );
    div()
        .relative()
        .size(px(side))
        .child(faint.border_color(gpui::white().opacity(0.25)))
        .child(lit.absolute().inset_0())
}

fn waits(cx: &App) -> AnyElement {
    let turns = Animation::new(Duration::from_millis(800)).repeat();
    let ring = div().id("waits").role(Role::Status).aria_label(cx.t("media.video.loading"));
    let ring = match cx.reduce_motion() {
        true => ring.child(circle(40., 3., -0.125, 0.25)).into_any_element(),
        false => ring
            .with_animation("spins", turns, |it, at| it.child(circle(40., 3., at - 0.125, 0.25)))
            .into_any_element(),
    };
    middle().child(ring).into_any_element()
}

impl Fills for Film {
    fn set_full(&mut self, is_full: bool, cx: &mut Context<Self>) {
        self.is_full = is_full;
        cx.notify();
    }
}

impl OwnWindow for Film {
    fn title(&self, cx: &App) -> SharedString {
        cx.t_with("media.video.windowTitleOf", &[("name", &self.name)])
    }

    fn bring_back(_: &mut Window, cx: &mut App) {
        Away::of(cx).update(cx, Away::bring_back);
    }
}

impl Focusable for Film {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Film {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status(cx);
        let (upper, lower) = self.radius();
        let corners =
            Corners { top_left: upper, top_right: upper, bottom_left: lower, bottom_right: lower };
        self.video.update(cx, |video, _| video.set_corners(corners));
        let poster = self.poster.clone().filter(|it| !it.read(cx).has_failed());
        let has_picture = self.video.read(cx).has_picture();
        let is_seen = has_picture && (self.has_started || poster.is_none());
        // Under the poster too: it takes the pictures, and says how large they're to be.
        let shown = div().absolute().inset_0().child(self.video.clone());
        let is_blank = poster.is_none() && !is_seen && !self.has_started;
        let over = match poster {
            _ if is_seen => None,
            Some(poster) => Some(div().absolute().inset_0().child(poster).into_any_element()),
            // Black, as what plays is.
            None if self.has_started => None,
            // Today's has a film there, of which its button leaves nothing to be seen.
            None => Some(blank(self.radius, cx).into_any_element()),
        };
        let surface = div().id("surface").absolute().inset_0().cursor_pointer().on_click(
            cx.listener(|this, click: &ClickEvent, window, cx| {
                this.toggle(window, cx);
                if click.click_count() == 2 {
                    this.toggle_full(window, cx);
                }
            }),
        );
        div()
            .id("film")
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|this, moved: &MouseMoveEvent, window, cx| {
                if this.pointer != moved.position {
                    this.pointer = moved.position;
                    this.poke(window, cx);
                }
            }))
            .on_hover(cx.listener(|this, is_over, _, cx| {
                this.is_over = *is_over;
                if !is_over {
                    (this.is_active, this.hides) = (false, None);
                }
                cx.notify();
            }))
            .map(|it| self.rounded(it))
            // It would show round a blank one's corners.
            .when(!is_blank, |it| it.bg(gpui::black()))
            .text_color(gpui::white())
            .child(placed(&self.place))
            .child(shown)
            .children(over)
            .child(surface)
            .when(status.waiting, |it| it.child(waits(cx)))
            .children(self.controls(&status, window, cx))
            .children(status.failed.map(|failed| self.trouble(failed, window, cx)))
            .when(self.spot == Spot::Message && !self.is_full, |it| {
                it.children(ring(&self.focus, self.radius, 0., window, cx))
            })
            .named("film")
    }
}
