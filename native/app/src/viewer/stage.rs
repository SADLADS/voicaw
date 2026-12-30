//! The picture itself in the viewer (`ImageStage`): it's zoomed with the wheel, by pinching and by pressing twice, moved by
//! dragging, and dragged aside for the next one. Each picture has its own, so each begins with all of it shown.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::FutureExt;
use gpui::{
    Bounds, Context, Corners, CursorStyle, DispatchPhase, EventEmitter, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, Render, Role,
    ScrollDelta, ScrollEvent, Task, Window, canvas, div, point, prelude::*, px, size,
};
use voicaw_client::zoom::{Fit, View};

use crate::look::Looks;
use crate::pictures::decode::{Drawn, Whole, follow, play, whole};
use crate::pictures::{Shot, file};
use crate::ui::{colour, ease_out, text};

/// Moved less than this, and let go of sooner than that, it was only pressed.
const STILL: f32 = 8.;
const SOON: Duration = Duration::from_millis(350);
/// Two of those so near each other are one for both.
const TWICE: Duration = Duration::from_millis(300);
const TWICE_NEAR: f32 = 30.;
/// Dragged aside this far, or this part of the room, it's gone.
const FAR: f32 = 60.;
const FAR_PART: f32 = 0.15;
/// How much it follows where there's no other.
const HELD_BACK: f32 = 0.3;
const GLIDES: f32 = 0.18;
/// Of the wheel, which comes in lines.
const LINE: f32 = 40.;
/// What a frame of one that moves has at most, in the screen's pixels.
const MOVING: (u32, u32) = (4096, 4096);

pub enum Told {
    Close,
    /// To the one after it, or before.
    Step(isize),
    Menu(Point<Pixels>),
}

enum State {
    Loading,
    /// The same picture, each half as large as the one before.
    Shown(Vec<Drawn>),
    Failed,
}

/// The mouse's button is down.
struct Held {
    from: Point<Pixels>,
    last: Point<Pixels>,
    since: Instant,
    is_still: bool,
    is_on_picture: bool,
    /// All of the picture is seen, so it's dragged for another.
    is_aside: bool,
}

/// From where it was to where it is.
struct Glide {
    from: (View, f32),
    since: Instant,
}

pub struct Stage {
    shot: Arc<Shot>,
    /// Whether there's one before it, and after it.
    others: (bool, bool),
    state: State,
    /// There's nothing to wait for, so nothing's said of it.
    is_here: bool,
    /// Its own size, once that's known.
    natural: Option<(f32, f32)>,
    place: Bounds<Pixels>,
    view: View,
    is_whole: bool,
    aside: f32,
    glide: Option<Glide>,
    held: Option<Held>,
    pressed: Option<(Instant, Point<Pixels>)>,
    _loading: Task<()>,
}

impl EventEmitter<Told> for Stage {}

impl Stage {
    pub fn new(shot: Arc<Shot>, others: (bool, bool), cx: &mut Context<Self>) -> Self {
        let coming = file(&shot.source, cx);
        let is_here = coming.clone().now_or_never().is_some();
        let loading = cx.spawn(async move |this, cx| {
            let file = coming.await;
            let opened = match file.clone() {
                Some(file) => cx.background_spawn(async move { whole(&file) }).await,
                None => None,
            };
            // Each fails once it's closed.
            match (opened, file) {
                (Some(Whole::Still(drawn)), _) => {
                    let _ = this.update(cx, |this, cx| this.show(drawn, cx));
                }
                (Some(Whole::Moves), Some(file)) => {
                    let show = |drawn, cx: &mut gpui::AsyncApp| {
                        this.update(cx, |this: &mut Self, cx| this.show(vec![drawn], cx)).is_ok()
                    };
                    follow(play(file, MOVING), show, cx).await;
                }
                _ => {
                    let _ = this.update(cx, |this, cx| {
                        this.state = State::Failed;
                        cx.notify();
                    });
                }
            }
        });
        cx.on_release(|this, cx| {
            if let State::Shown(drawn) = std::mem::replace(&mut this.state, State::Loading) {
                drawn.into_iter().for_each(|it| cx.drop_image(it.image, None));
            }
        })
        .detach();
        Self {
            natural: shot.extent.map(|(width, height)| (width as f32, height as f32)),
            shot,
            others,
            state: State::Loading,
            is_here,
            place: Bounds::default(),
            view: View { scale: 1., x: 0., y: 0. },
            is_whole: true,
            aside: 0.,
            glide: None,
            held: None,
            pressed: None,
            _loading: loading,
        }
    }

    fn show(&mut self, drawn: Vec<Drawn>, cx: &mut Context<Self>) {
        let natural = drawn.first().map(|it| (it.natural.0 as f32, it.natural.1 as f32));
        if let State::Shown(before) = std::mem::replace(&mut self.state, State::Shown(drawn)) {
            before.into_iter().for_each(|it| cx.drop_image(it.image, None));
        }
        if self.natural != natural {
            self.natural = natural;
            self.fits();
        }
        cx.notify();
    }

    pub fn is_shown(&self) -> bool {
        matches!(self.state, State::Shown(_))
    }

    /// How large it's shown.
    pub fn percent(&self) -> Option<u32> {
        let is_known = self.is_shown() && self.fit().is_some();
        is_known.then_some((self.view.scale * 100.).round() as u32)
    }

    /// None until its size and the room for it are known.
    fn fit(&self) -> Option<Fit> {
        let room = (f32::from(self.place.size.width), f32::from(self.place.size.height));
        Some(Fit { room, picture: self.natural.filter(|_| room.0 > 0.)? })
    }

    /// The room or the picture is another.
    fn fits(&mut self) {
        let Some(fit) = self.fit() else { return };
        self.glide = None;
        self.view = if self.is_whole { fit.whole() } else { fit.within(self.view) };
    }

    fn look(&mut self, view: View, glides: bool, cx: &mut Context<Self>) {
        let Some(fit) = self.fit() else { return };
        self.glide = (glides && !cx.reduce_motion())
            .then(|| Glide { from: self.seen(), since: Instant::now() });
        self.view = fit.within(view);
        self.is_whole = !fit.is_zoomed(&self.view);
        cx.notify();
    }

    pub fn zoom_by(&mut self, by: f32, cx: &mut Context<Self>) {
        let Some(fit) = self.fit() else { return };
        self.look(fit.zoomed(&self.view, self.view.scale * by, (0., 0.)), true, cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        if let Some(fit) = self.fit() {
            self.look(fit.whole(), true, cx);
        }
    }

    /// Back to the middle, after it was dragged aside.
    fn springs_back(&mut self, cx: &mut Context<Self>) {
        self.glide =
            (!cx.reduce_motion()).then(|| Glide { from: self.seen(), since: Instant::now() });
        self.aside = 0.;
        cx.notify();
    }

    /// Where it is just now, and how far aside.
    fn seen(&self) -> (View, f32) {
        let Some(glide) = &self.glide else { return (self.view, self.aside) };
        let done = ease_out((glide.since.elapsed().as_secs_f32() / GLIDES).min(1.));
        let between = |from: f32, to: f32| from + (to - from) * done;
        let (from, aside) = glide.from;
        let view = View {
            scale: between(from.scale, self.view.scale),
            x: between(from.x, self.view.x),
            y: between(from.y, self.view.y),
        };
        (view, between(aside, self.aside))
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        let (width, height) = self.natural.filter(|_| self.is_shown())?;
        let (view, aside) = self.seen();
        let middle = self.place.center() + point(px(view.x + aside), px(view.y));
        Some(Bounds::centered_at(middle, size(px(width * view.scale), px(height * view.scale))))
    }

    fn is_on_picture(&self, at: Point<Pixels>) -> bool {
        self.bounds().is_some_and(|bounds| bounds.contains(&at))
    }

    /// From the middle of the room.
    fn off_middle(&self, at: Point<Pixels>) -> (f32, f32) {
        let from = at - self.place.center();
        (from.x.into(), from.y.into())
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(fit) = self.fit() else { return };
        // Down is less than nothing here, and more in a browser.
        let by = match event.delta {
            ScrollDelta::Lines(by) => by.y * LINE,
            ScrollDelta::Pixels(by) => by.y.into(),
        };
        let by = (by * if event.modifiers.control { 0.01 } else { 0.002 }).exp();
        let at = self.off_middle(event.position);
        self.look(fit.zoomed(&self.view, self.view.scale * by, at), false, cx);
    }

    fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(fit) = self.fit() else { return };
        let at = self.off_middle(event.position);
        let scale = self.view.scale * (1. + event.delta).max(0.1);
        self.look(fit.zoomed(&self.view, scale, at), false, cx);
    }

    fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.held = Some(Held {
            from: event.position,
            last: event.position,
            since: Instant::now(),
            is_still: true,
            is_on_picture: self.is_on_picture(event.position),
            is_aside: self.fit().is_none_or(|fit| !fit.is_zoomed(&self.view)),
        });
        cx.notify();
    }

    fn drag(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(held) = &mut self.held else { return };
        let (all, by) = (to - held.from, to - held.last);
        held.last = to;
        held.is_still &= all.magnitude() <= f64::from(STILL);
        if held.is_aside {
            let across = f32::from(all.x);
            let goes = if across < 0. { self.others.1 } else { self.others.0 };
            self.aside = if goes { across } else { across * HELD_BACK };
            self.glide = None;
            return cx.notify();
        }
        let View { scale, x, y } = self.view;
        self.look(View { scale, x: x + f32::from(by.x), y: y + f32::from(by.y) }, false, cx);
    }

    fn let_go(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(held) = self.held.take() else { return };
        cx.notify();
        if !held.is_still {
            if held.is_aside {
                let by = at - held.from;
                let (across, down) = (f32::from(by.x), f32::from(by.y));
                let far = FAR.max(f32::from(self.place.size.width) * FAR_PART);
                let goes = if across < 0. { self.others.1 } else { self.others.0 };
                if goes && across.abs() > far && across.abs() > down.abs() {
                    return cx.emit(Told::Step(if across < 0. { 1 } else { -1 }));
                }
                self.springs_back(cx);
            }
            return;
        }
        // It may have moved a little.
        if self.aside != 0. {
            self.springs_back(cx);
        }
        if held.since.elapsed() > SOON {
            return;
        }
        let now = Instant::now();
        let is_twice = self.pressed.take().is_some_and(|(before, there)| {
            now - before < TWICE && (at - there).magnitude() < f64::from(TWICE_NEAR)
        });
        if is_twice {
            if let Some(fit) = self.fit() {
                self.look(fit.toggled(&self.view, self.off_middle(at)), true, cx);
            }
            return;
        }
        self.pressed = Some((now, at));
        if !held.is_on_picture {
            cx.emit(Told::Close);
        }
    }

    /// The smallest of them that's as large as it's drawn.
    fn draws(&self, width: f32) -> Option<&Drawn> {
        let State::Shown(drawn) = &self.state else { return None };
        let is_enough = |it: &&Drawn| it.image.size(0).width.0 as f32 >= width * 0.99;
        drawn.iter().rev().find(is_enough).or_else(|| drawn.first())
    }

    fn draw(&self, window: &mut Window) {
        let Some(bounds) = self.bounds() else { return };
        let width = f32::from(bounds.size.width) * window.scale_factor();
        if let Some(drawn) = self.draws(width) {
            // Fails only for a picture without any size.
            let _ = window.paint_image(
                bounds,
                bounds,
                Corners::default(),
                drawn.image.clone(),
                0,
                false,
            );
        }
        if self.glide.as_ref().is_some_and(|it| it.since.elapsed().as_secs_f32() < GLIDES) {
            window.request_animation_frame();
        }
    }

    /// Draws it, and follows the mouse out of the room too.
    fn picture(&self, cx: &mut Context<Self>) -> impl IntoElement + Styled + use<> {
        let (measured, drawn) = (cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                measured.update(cx, |this, cx| {
                    let is_other = this.place.size != bounds.size;
                    this.place = bounds;
                    if is_other {
                        this.fits();
                        // What changes while it's drawn isn't drawn by itself.
                        let this = cx.entity();
                        cx.defer(move |cx| this.update(cx, |_, cx| cx.notify()));
                    }
                });
                window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal)
            },
            move |_, area, window, cx| {
                let this = drawn.read(cx);
                let is_zoomed = this.fit().is_some_and(|fit| fit.is_zoomed(&this.view));
                let is_on = this.is_on_picture(window.mouse_position());
                let cursor = match this.held {
                    Some(_) if is_zoomed => CursorStyle::ClosedHand,
                    None if is_zoomed => CursorStyle::OpenHand,
                    _ if is_on => CursorStyle::PointingHand,
                    _ => CursorStyle::Arrow,
                };
                window.set_cursor_style(cursor, &area);
                this.draw(window);
                let (moves, ends) = (drawn.clone(), drawn.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    if moves.read(cx).held.is_some() {
                        return moves.update(cx, |this, cx| this.drag(event.position, cx));
                    }
                    if moves.read(cx).is_on_picture(event.position) != is_on {
                        // Another cursor.
                        moves.update(cx, |_, cx| cx.notify());
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    let is_it =
                        phase == DispatchPhase::Capture && event.button == MouseButton::Left;
                    if is_it && ends.read(cx).held.is_some() {
                        ends.update(cx, |this, cx| this.let_go(event.position, cx));
                    }
                });
            },
        )
    }
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let says = match self.state {
            State::Failed => Some("media.viewer.loadFailed"),
            State::Loading if !self.is_here => Some("media.viewer.decrypting"),
            _ => None,
        };
        let says = says.map(|says| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(colour(cx.colours().fg_muted))
                .child(text(cx.t(says)))
        });
        let menu = cx.listener(|this, event: &MouseDownEvent, _, cx| {
            if this.is_on_picture(event.position) {
                cx.emit(Told::Menu(event.position));
            }
        });
        div()
            .id("stage")
            .role(Role::Image)
            .aria_label(self.shot.name.clone())
            .size_full()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, menu)
            .on_scroll(cx.listener(Self::wheel))
            .on_pinch(cx.listener(Self::pinch))
            .child(self.picture(cx).size_full())
            .children(says)
    }
}
