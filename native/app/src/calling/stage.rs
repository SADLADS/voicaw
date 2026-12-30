//! Somebody's screen or camera, large (`StreamView.jsx`): zoomed with the wheel, by pinching or from its bar, moved by
//! dragging, and over all of the screen when it's pressed twice.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Corners, CursorStyle, DispatchPhase, Entity,
    EventEmitter, FocusHandle, Focusable, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PinchEvent, Pixels, Point, Render, Role, ScrollEvent, ScrollHandle, SharedString,
    Task, Window, canvas, div, prelude::*, px,
};
use voicaw_call::{Camera, Person, What};
use voicaw_client::zoom::{Screen, View};

use super::Calling;
use super::face::{Face, face};
use super::room::Now;
use super::show::Show;
use crate::film::hide_pointer;
use crate::full::{self, Fills, Leave};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::own_window::OwnWindow;
use crate::ui::{colour, ease_out, placed, text, zooms};

/// Its corners.
const ROUND: f32 = 8.;
/// How long its bar stays after the pointer was moved.
const STAYS: Duration = Duration::from_secs(3);
/// Zoomed with a button, in seconds.
const GLIDES: f32 = 0.15;
/// Somebody's picture before their camera comes, and while it's paused.
const PICTURE: f32 = 96.;
const SMALL_PICTURE: f32 = 56.;

/// Where it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Over the chat that the call's in.
    Page,
    Corner,
    /// One of its own.
    Window,
}

pub struct StageView {
    pub(super) home: Entity<Home>,
    pub(super) calling: Entity<Calling>,
    pub(super) who: String,
    pub(super) what: What,
    pub(super) spot: Spot,
    show: Entity<Show>,
    /// How large it comes, once that's known.
    pub(super) natural: Option<(u32, u32)>,
    pub(super) view: View,
    /// From where, and since when it moves to there.
    glide: Option<(View, Instant)>,
    place: Rc<Cell<Bounds<Pixels>>>,
    /// Where the pointer was last while it's dragged.
    held: Option<Point<Pixels>>,
    pub(super) is_full: bool,
    is_idle: bool,
    rests: Task<()>,
    /// Where the pointer was, as the toolkit also tells of it when only what's under it changes.
    pointer: Point<Pixels>,
    is_over: bool,
    pub(super) is_over_bar: bool,
    pub(super) is_over_volume: bool,
    pub(super) is_over_zoom: bool,
    /// How loud it was before it was silent.
    pub(super) loud: f32,
    pub(super) open: Option<Popup>,
    /// Of who watches.
    pub(super) scroll: ScrollHandle,
    pub(super) bar: FocusHandle,
    pub(super) watchers: FocusHandle,
    pub(super) quality: FocusHandle,
    focus: FocusHandle,
}

/// What's open over its bar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    Watchers,
    Quality,
}

impl EventEmitter<Leave> for StageView {}

/// What's large just now.
fn stage_of(calling: &Entity<Calling>, cx: &App) -> Option<(String, What)> {
    let looking = calling.read(cx).looking();
    looking.stage().map(|(what, who)| (who.to_owned(), what))
}

impl StageView {
    /// Of what's large just now, and of whatever is after that.
    pub fn new(
        home: Entity<Home>,
        calling: Entity<Calling>,
        spot: Spot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (who, what) = stage_of(&calling, cx).unwrap_or((String::new(), What::Screen));
        let show = Self::show(&calling, (&who, what), cx);
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&calling, |this, calling, cx| {
            if let Some(stage) = stage_of(&calling, cx) {
                this.turn_to(stage, cx);
            }
            cx.notify();
        })
        .detach();
        let [watchers, quality] = [(); 2].map(|()| cx.focus_handle().tab_stop(true));
        for (button, popup) in [(&watchers, Popup::Watchers), (&quality, Popup::Quality)] {
            cx.on_blur(button, window, move |this, _, cx| {
                // The other one may be open by now.
                this.open.take_if(|open| *open == popup);
                cx.notify();
            })
            .detach();
        }
        let mut this = Self {
            home,
            calling,
            who,
            what,
            spot,
            natural: show.read(cx).natural(),
            show,
            view: Screen::WHOLE,
            glide: None,
            place: Rc::default(),
            held: None,
            is_full: false,
            is_idle: false,
            rests: Task::ready(()),
            pointer: window.mouse_position(),
            is_over: false,
            is_over_bar: false,
            is_over_volume: false,
            is_over_zoom: false,
            loud: 1.,
            open: None,
            scroll: ScrollHandle::new(),
            bar: cx.focus_handle(),
            watchers,
            quality,
            focus: cx.focus_handle(),
        };
        this.wake(window, cx);
        this
    }

    fn show(
        calling: &Entity<Calling>,
        (who, what): (&str, What),
        cx: &mut Context<Self>,
    ) -> Entity<Show> {
        let (calling, of) = (calling.clone(), (who.to_owned(), what));
        let show = cx.new(|cx| Show::new(calling, of, false, cx));
        // It tells of every picture.
        cx.observe(&show, |this, show, cx| {
            let natural = show.read(cx).natural();
            if this.show == show && this.natural != natural {
                this.natural = natural;
                cx.notify();
            }
        })
        .detach();
        show
    }

    /// Something else is large.
    fn turn_to(&mut self, (who, what): (String, What), cx: &mut Context<Self>) {
        if (&self.who, self.what) == (&who, what) {
            return;
        }
        if self.is_full && self.spot != Spot::Window {
            cx.emit(Leave);
        }
        self.show = Self::show(&self.calling, (&who, what), cx);
        (self.who, self.what, self.natural) = (who, what, self.show.read(cx).natural());
        (self.view, self.glide, self.held, self.open) = (Screen::WHOLE, None, None, None);
    }

    /// Whose it is, as whoever's logged in knows them.
    pub(super) fn name(&self, now: Option<&Now>, cx: &App) -> SharedString {
        if self.is_ours(now) {
            let home = self.home.read(cx);
            return home.directory().name(home.directory().me()).to_owned().into();
        }
        match now.and_then(|now| self.person(now)) {
            Some(one) => self.name_of(one, cx),
            None => cx.t("calls.group.someone"),
        }
    }

    pub(super) fn is_ours(&self, now: Option<&Now>) -> bool {
        now.is_some_and(|now| now.me == self.who)
    }

    /// Whoever it is.
    pub(super) fn is_muted(&self, now: &Now, cx: &App) -> bool {
        match self.is_ours(Some(now)) {
            true => cx.settings().muting.is_silent(),
            false => self.person(now).is_some_and(|one| one.is_muted),
        }
    }

    pub(super) fn name_of(&self, one: &Person, cx: &App) -> SharedString {
        let home = self.home.read(cx);
        let directory = home.directory();
        match one.id.parse().map_or("", |id| directory.name(id)) {
            "" => one.name.clone().into(),
            name => name.to_owned().into(),
        }
    }

    /// Over all of the screen.
    pub fn is_full(&self) -> bool {
        self.is_full
    }

    /// Something was just done with it: its bar is there for a while.
    pub(super) fn wake(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.is_idle = false;
        self.rests = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(STAYS).await;
            // Gone with it.
            let _ = this.update_in(cx, |this, window, cx| {
                this.is_idle = true;
                if this.is_full && this.is_over && !this.has_bar(window, cx) {
                    hide_pointer();
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    pub(super) fn has_bar(&self, window: &Window, cx: &App) -> bool {
        // Its own focus is only from a press beside its buttons.
        let is_used = self.bar.contains_focused(window, cx) && !self.bar.is_focused(window);
        !self.is_idle || self.is_over_bar || is_used || self.spot == Spot::Corner
    }

    fn screen(&self) -> Screen {
        let room = self.place.get().size;
        let natural = self.natural.map(|(width, height)| (width as f32, height as f32));
        Screen { room: (room.width.into(), room.height.into()), natural }
    }

    fn look(&mut self, view: View, glides: bool, cx: &mut Context<Self>) {
        self.glide = (glides && !cx.reduce_motion()).then(|| (self.seen(), Instant::now()));
        self.view = view;
        cx.notify();
    }

    /// From its middle.
    pub(super) fn zoom_to(&mut self, scale: f32, glides: bool, cx: &mut Context<Self>) {
        self.look(self.screen().zoomed(&self.view, scale, (0., 0.)), glides, cx);
    }

    /// Where it is just now.
    fn seen(&self) -> View {
        let Some((from, since)) = self.glide else { return self.view };
        let done = ease_out((since.elapsed().as_secs_f32() / GLIDES).min(1.));
        let between = |from: f32, to: f32| from + (to - from) * done;
        View {
            scale: between(from.scale, self.view.scale),
            x: between(from.x, self.view.x),
            y: between(from.y, self.view.y),
        }
    }

    fn off_middle(&self, at: Point<Pixels>) -> (f32, f32) {
        let from = at - self.place.get().center();
        (from.x.into(), from.y.into())
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_over_bar {
            return;
        }
        cx.stop_propagation();
        let (scale, at) = (self.view.scale * zooms(event), self.off_middle(event.position));
        self.look(self.screen().zoomed(&self.view, scale, at), false, cx);
    }

    fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (scale, at) = (self.view.scale * (1. + event.delta), self.off_middle(event.position));
        self.look(self.screen().zoomed(&self.view, scale.max(0.1), at), false, cx);
    }

    fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_over_bar {
            self.held = Some(event.position);
            cx.notify();
        }
    }

    fn moved(&mut self, to: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let is_moved = std::mem::replace(&mut self.pointer, to) != to;
        if is_moved && self.place.get().contains(&to) {
            self.wake(window, cx);
        }
        let Some(from) = self.held.replace(to) else {
            self.held = None;
            return;
        };
        if !Screen::is_zoomed(&self.view) {
            return;
        }
        let View { scale, x, y } = self.view;
        let by = to - from;
        let view = View { scale, x: x + f32::from(by.x), y: y + f32::from(by.y) };
        self.look(self.screen().within(view), false, cx);
    }

    pub fn toggle_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.spot == Spot::Window {
            return window.toggle_fullscreen();
        }
        full::toggle(cx.entity(), self.is_full, window, cx);
    }

    /// Whose it is, as the call has them.
    pub(super) fn person<'a>(&self, now: &'a Now) -> Option<&'a Person> {
        now.others.iter().find(|one| one.id == self.who)
    }

    /// Follows the mouse out of it too.
    fn follows(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let cursor = match Screen::is_zoomed(&self.view) {
            true if self.held.is_some() => CursorStyle::ClosedHand,
            true => CursorStyle::OpenHand,
            false => CursorStyle::Arrow,
        };
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |_, area, window, _| {
                window.set_cursor_style(cursor, &area);
                let ends = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        this.update(cx, |this, cx| this.moved(event.position, window, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    let is_it =
                        phase == DispatchPhase::Capture && event.button == MouseButton::Left;
                    if is_it && ends.read(cx).held.is_some() {
                        ends.update(cx, |this, cx| {
                            this.held = None;
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    /// Until there's something to be seen.
    fn waits(
        &self,
        now: &Now,
        is_paused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let middle = || {
            let it = div().absolute().inset_0().flex().flex_col();
            it.items_center().justify_center().gap(px(8.))
        };
        if self.what == What::Screen {
            let is_here = now.sights.iter().any(|it| it.is_of(&self.who, self.what));
            let muted = colour(cx.colours().fg_muted);
            return (!is_here).then(|| {
                middle()
                    .text_color(muted)
                    .child(text(cx.t("voice.stream.loading")))
                    .into_any_element()
            });
        }
        let who = self.who.parse().ok().filter(|_| is_paused || self.natural.is_none())?;
        let side = if self.spot == Spot::Corner { SMALL_PICTURE } else { PICTURE };
        let how = Face { side, ring: 0., is_speaking: false };
        let (home, name) = (self.home.clone(), self.name(Some(now), cx));
        let face = home.update(cx, |home, cx| face(who, &name, how, home, window, cx));
        let paused = is_paused.then(|| text(cx.t("voice.camera.paused")));
        Some(middle().child(face).children(paused).into_any_element())
    }
}

impl Fills for StageView {
    fn set_full(&mut self, is_full: bool, cx: &mut Context<Self>) {
        self.is_full = is_full;
        // Nothing tells of the pointer leaving what's drawn elsewhere from now on.
        (self.is_over, self.is_over_bar, self.is_over_volume, self.is_over_zoom) =
            Default::default();
        self.held = None;
        cx.notify();
    }
}

impl OwnWindow for StageView {
    fn title(&self, cx: &App) -> SharedString {
        let now = self.calling.read(cx).now();
        let name = self.name(now.as_ref(), cx);
        match self.what {
            What::Camera if self.is_ours(now.as_ref()) => cx.t("voice.camera.ownWindowTitle"),
            What::Camera => cx.t_with("voice.camera.windowTitle", &[("name", &name)]),
            _ if self.is_ours(now.as_ref()) => cx.t("voice.stream.ownWindowTitle"),
            _ => cx.t_with("voice.stream.windowTitle", &[("name", &name)]),
        }
    }

    fn bring_back(_: &mut Window, cx: &mut App) {
        let calling = Home::of(cx).and_then(|home| home.read(cx).calling().cloned());
        if let Some(calling) = calling {
            calling.update(cx, |calling, cx| calling.set_in_window(false, cx));
        }
    }
}

impl Focusable for StageView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for StageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(now) = self.calling.read(cx).now() else { return div().into_any_element() };
        // The room or what's in it may be another.
        self.view = self.screen().within(self.view);
        let seen = self.seen();
        if self.glide.is_some_and(|(_, since)| since.elapsed().as_secs_f32() < GLIDES) {
            window.request_animation_frame();
        }
        let is_edged = self.is_full || self.spot == Spot::Window;
        let round = if is_edged { px(0.) } else { px(ROUND) };
        self.show.update(cx, |show, _| {
            show.look(seen);
            show.set_corners(Corners::all(round));
        });
        let is_camera = self.what == What::Camera;
        let is_paused = is_camera && now.camera_of(&self.who) != Camera::On;
        let is_muted = self.is_muted(&now, cx);
        let is_speaking = is_camera && !is_muted && now.speaking.contains(&self.who);
        let name = self.name(Some(&now), cx);
        let label = match self.what {
            What::Camera if self.is_ours(Some(&now)) => cx.t("voice.camera.yourCamera"),
            What::Camera => cx.t_with("voice.camera.cameraOf", &[("name", &name)]),
            _ => cx.t_with("voice.stream.screenOf", &[("name", &name)]),
        };
        let picture = div()
            .id("stage-picture")
            .role(Role::Image)
            .aria_label(label)
            .size_full()
            .when(!is_paused, |it| it.child(self.show.clone()));
        let online = colour(cx.colours().online);
        let known_as = match self.what {
            What::Camera if is_paused => "stage-paused",
            _ if self.natural.is_none() => "stage-waits",
            What::Camera => "stage-camera",
            _ => "stage-screen",
        };
        div()
            .id("stage")
            .named("stage")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(round)
            .bg(gpui::black())
            .text_color(gpui::white())
            .on_hover(cx.listener(|this, is_over, _, _| this.is_over = *is_over))
            // In the corner it's dragged itself.
            .when(self.spot != Spot::Corner, |it| {
                it.on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .on_scroll(cx.listener(Self::wheel))
                    .on_pinch(cx.listener(Self::pinch))
            })
            .on_click(cx.listener(|this, click: &ClickEvent, window, cx| {
                if click.click_count() == 2 {
                    this.toggle_full(window, cx);
                }
            }))
            .child(placed(&self.place))
            .child(div().size_full().named(known_as).child(picture))
            .children(self.waits(&now, is_paused, window, cx))
            .when(self.spot != Spot::Corner, |it| it.child(self.follows(cx)))
            .child(self.controls(&now, window, cx))
            .when(is_speaking, |it| {
                let ring = div().absolute().inset_0().rounded(round);
                it.child(ring.border_2().border_color(online).named("stage-speaks"))
            })
            .into_any_element()
    }
}
