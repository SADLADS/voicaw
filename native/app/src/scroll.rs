//! What's longer than the place it's seen in: the wheel, which glides as in Chrome, the bar beside it, and the keys
//! (today's app has the browser's own, with the colours of SCROLLBARS in voicaw.css).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Along, App, Axis, Bounds, Context, DispatchPhase, Div, ElementId, Entity, Hitbox,
    HitboxBehavior, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PathBuilder, Pixels, Point, ScrollEvent, ScrollHandle, Stateful, Styled, Task,
    Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::look::Looks;
use crate::ui::{colour, ease};

/// A wheel's notch is three of them, which is as far as in Chrome. Windows' own setting can make it more.
pub const LINE: Pixels = if cfg!(windows) { px(100. / 3.) } else { px(40.) };

/// How wide the bar is, its handle in the middle of it, and the arrows at its ends.
pub const BAR: f32 = 10.;
const THUMB: f32 = 6.;
const ARROW: f32 = 12.;
const SHORTEST: f32 = 11.;

/// What an arrow, on the bar or the keyboard, moves it by, and how much of what's seen a page is.
const STEP: Pixels = px(40.);
const PAGE: f32 = 0.875;

/// While the bar's held somewhere else than its handle.
const REPEATS_AFTER: Duration = Duration::from_millis(250);
const REPEATS_EVERY: Duration = Duration::from_millis(50);

/// Which colours the bar has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    Page,
    /// Of the left side.
    Side,
    /// There's none.
    Hidden,
}

/// How far it's scrolled, how far it can be, and how much is seen of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    pub at: Pixels,
    pub furthest: Pixels,
    pub seen: Pixels,
}

/// Something that can be scrolled. It says where it was when it was last drawn.
pub trait Scrolled: Clone + 'static {
    fn reach(&self, cx: &App) -> Reach;
    /// Further down, or up. Never past its ends.
    fn scroll_by(&self, by: Pixels, cx: &mut App);
}

/// The same handle, to the side.
#[derive(Clone)]
struct Sideways(ScrollHandle);

impl Scrolled for Sideways {
    fn reach(&self, _: &App) -> Reach {
        Reach {
            at: -self.0.offset().x,
            furthest: self.0.max_offset().x,
            seen: self.0.bounds().size.width,
        }
    }

    fn scroll_by(&self, by: Pixels, cx: &mut App) {
        let (Reach { at, furthest, .. }, y) = (self.reach(cx), self.0.offset().y);
        self.0.set_offset(point(-(at + by).clamp(px(0.), furthest), y));
    }
}

impl Scrolled for ScrollHandle {
    fn reach(&self, _: &App) -> Reach {
        Reach {
            at: -self.offset().y,
            furthest: self.max_offset().y,
            seen: self.bounds().size.height,
        }
    }

    fn scroll_by(&self, by: Pixels, cx: &mut App) {
        let (Reach { at, furthest, .. }, x) = (self.reach(cx), self.offset().x);
        self.set_offset(point(x, -(at + by).clamp(px(0.), furthest)));
    }
}

/// For what draws itself: it says here how long it is, and draws itself as far down as this says.
#[derive(Clone, Default)]
pub struct Place(Rc<Cell<Reach>>);

impl Place {
    pub fn get(&self) -> Reach {
        self.0.get()
    }

    /// Never past its ends.
    pub fn set(&self, reach: Reach) {
        let furthest = reach.furthest.max(px(0.));
        self.0.set(Reach { at: reach.at.clamp(px(0.), furthest), furthest, ..reach });
    }
}

impl Scrolled for Place {
    fn reach(&self, _: &App) -> Reach {
        self.get()
    }

    fn scroll_by(&self, by: Pixels, _: &mut App) {
        let reach = self.get();
        self.set(Reach { at: reach.at + by, ..reach });
    }
}

/// On its way, as Chrome does it (`ScrollOffsetAnimationCurve`): further is quicker, and a second notch goes on at the
/// speed of the first.
#[derive(Clone, Copy)]
struct Glide {
    by: f32,
    done: f32,
    since: Instant,
    lasts: f32,
    ease: [f32; 4],
    /// Wherever that is by then: more may come on the way.
    is_to_end: bool,
}

impl Glide {
    /// `speed`: pixels in a second, already.
    fn new(by: f32, speed: f32, now: Instant) -> Self {
        // In sixtieths of a second: twelve for a notch, six at most for four of them.
        let lasts = (12. - (by.abs() - 120.) / 60.).clamp(6., 12.) / 60.;
        // Ease-in-out, but it starts as fast as it was.
        let slope = if by == 0. { 0. } else { (speed * lasts / by).clamp(-1000., 1000.) };
        let along = 0.42 / slope.hypot(1.);
        Self {
            by,
            done: 0.,
            since: now,
            lasts,
            ease: [along, slope * along, 0.58, 1.],
            is_to_end: false,
        }
    }

    fn at(&self, now: Instant) -> f32 {
        let gone = now.saturating_duration_since(self.since).as_secs_f32() / self.lasts;
        if gone >= 1. { self.by } else { self.by * ease(self.ease, gone) }
    }

    fn speed(&self, now: Instant) -> f32 {
        const MOMENT: f32 = 0.004;
        (self.at(now + Duration::from_secs_f32(MOMENT)) - self.at(now)) / MOMENT
    }
}

enum Held {
    /// How far down the handle it's held.
    Thumb(f32),
    /// Beside it: it goes on that way until it's let go.
    Beside { _again: Task<()> },
}

struct Scrolling<S> {
    source: S,
    axis: Axis,
    glide: Option<Glide>,
    held: Option<Held>,
    pointer: Point<Pixels>,
    /// Where the bar is, in the window.
    bar: Bounds<Pixels>,
    has_bar: bool,
}

/// Where the handle is on a bar of that height, and how long.
fn thumb(reach: &Reach, height: f32) -> Option<(f32, f32)> {
    let way = height - 2. * ARROW;
    let (at, furthest, seen) =
        (f32::from(reach.at), f32::from(reach.furthest), f32::from(reach.seen));
    if furthest <= 0. || way < SHORTEST {
        return None;
    }
    let long = (way * seen / (seen + furthest)).max(SHORTEST);
    Some((ARROW + (way - long) * at / furthest, long))
}

impl<S: Scrolled> Scrolling<S> {
    /// Before it's laid out: a bit further, if it's on its way.
    fn move_on(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(glide) = &mut self.glide else { return };
        let now = Instant::now();
        let at = glide.at(now);
        let by = at - std::mem::replace(&mut glide.done, at);
        let (is_there, is_to_end) = (at == glide.by, glide.is_to_end);
        self.source.clone().scroll_by(px(by), cx);
        if is_there {
            let reach = self.source.reach(cx);
            let left = f32::from(reach.furthest - reach.at);
            let goes_on = is_to_end && left > 0.;
            self.glide = goes_on.then(|| Glide { is_to_end, ..Glide::new(left, 0., now) });
        }
        if self.glide.is_some() {
            window.request_animation_frame();
        }
    }

    /// Whether there's anything more that way.
    fn can(&self, by: Pixels, cx: &App) -> bool {
        let reach = self.source.reach(cx);
        let left = self.glide.map_or(0., |glide| glide.by - glide.done);
        let to = reach.at + px(left);
        if by > px(0.) {
            to < reach.furthest || reach.at < reach.furthest
        } else {
            reach.at > px(0.)
        }
    }

    fn glide(&mut self, by: Pixels, cx: &mut Context<Self>) {
        let now = Instant::now();
        let reach = self.source.reach(cx);
        let (left, speed) =
            self.glide.map_or((0., 0.), |glide| (glide.by - glide.done, glide.speed(now)));
        let to = (reach.at + px(left) + by).clamp(px(0.), reach.furthest);
        let by = to - reach.at;
        if cx.reduce_motion() {
            self.glide = None;
            self.source.clone().scroll_by(by, cx);
        } else {
            let is_to_end = to >= reach.furthest;
            self.glide =
                (by != px(0.)).then(|| Glide { is_to_end, ..Glide::new(by.into(), speed, now) });
        }
        cx.notify();
    }

    fn jump(&mut self, by: Pixels, cx: &mut Context<Self>) {
        self.glide = None;
        self.source.clone().scroll_by(by, cx);
        cx.notify();
    }

    /// False: it's for what's around this.
    fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        let by = -event.delta.pixel_delta(LINE).along(self.axis);
        if by == px(0.) || event.modifiers.secondary(cx) || !self.can(by, cx) {
            return false;
        }
        // Fingers on a pad have a glide of their own.
        if event.delta.precise() || by.abs() < LINE {
            self.jump(by, cx)
        } else {
            self.glide(by, cx)
        }
        true
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let (reach, held) = (self.source.reach(cx), event.keystroke.modifiers);
        if held.control || held.alt || held.platform || held.shift || reach.furthest <= px(0.) {
            return;
        }
        let by = match event.keystroke.key.as_str() {
            "left" if self.axis == Axis::Horizontal => -STEP,
            "right" if self.axis == Axis::Horizontal => STEP,
            _ if self.axis == Axis::Horizontal => return,
            "up" => -STEP,
            "down" => STEP,
            "pageup" => reach.seen * -PAGE,
            "pagedown" => reach.seen * PAGE,
            "home" => -reach.at - reach.furthest,
            "end" => reach.furthest * 2.,
            _ => return,
        };
        cx.stop_propagation();
        self.glide(by, cx);
    }

    fn press(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        self.pointer = event.position;
        let (y, height) = self.on_bar();
        let Some((top, long)) = thumb(&self.source.reach(cx), height) else { return };
        if (top..top + long).contains(&y) {
            self.glide = None;
            self.held = Some(Held::Thumb(y - top));
            return;
        }
        self.beside(cx);
        let again = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REPEATS_AFTER).await;
            while this.update(cx, |this, cx| this.beside(cx)).is_ok() {
                cx.background_executor().timer(REPEATS_EVERY).await;
            }
        });
        self.held = Some(Held::Beside { _again: again });
    }

    /// How far down the bar the pointer is, and how long that is.
    fn on_bar(&self) -> (f32, f32) {
        let start = self.bar.origin.along(self.axis);
        ((self.pointer.along(self.axis) - start).into(), self.bar.size.along(self.axis).into())
    }

    /// An arrow, or a page towards the pointer until the handle's there.
    fn beside(&mut self, cx: &mut Context<Self>) {
        let (reach, (y, height)) = (self.source.reach(cx), self.on_bar());
        let left = self.glide.map_or(0., |glide| glide.by - glide.done);
        let then = Reach { at: reach.at + px(left), ..reach };
        let Some((top, long)) = thumb(&then, height) else { return };
        let by = match y {
            y if y < ARROW => -STEP,
            y if y >= height - ARROW => STEP,
            y if y < top => reach.seen * -PAGE,
            y if y >= top + long => reach.seen * PAGE,
            _ => return,
        };
        self.glide(by, cx);
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.held = None;
            return;
        }
        self.pointer = event.position;
        let Some(Held::Thumb(grip)) = self.held else { return };
        let (reach, (y, height)) = (self.source.reach(cx), self.on_bar());
        let Some((_, long)) = thumb(&reach, height) else { return };
        let way = height - 2. * ARROW - long;
        if way > 0. {
            let to = reach.furthest * ((y - grip - ARROW) / way).clamp(0., 1.);
            self.jump(to - reach.at, cx);
        }
    }

    /// Now that it's laid out. The bar takes room of its own, so it's laid out again when it comes or goes.
    fn placed(&mut self, bounds: Bounds<Pixels>, bar: Bar, cx: &mut Context<Self>) {
        self.bar = match self.axis {
            Axis::Vertical => Bounds::new(
                point(bounds.right() - px(BAR), bounds.top()),
                size(px(BAR), bounds.size.height),
            ),
            Axis::Horizontal => Bounds::new(
                point(bounds.left(), bounds.bottom() - px(BAR)),
                size(bounds.size.width, px(BAR)),
            ),
        };
        let has_bar = bar != Bar::Hidden && self.source.reach(cx).furthest > px(0.);
        if self.has_bar != has_bar {
            self.has_bar = has_bar;
            cx.notify();
        }
    }
}

fn paint_bar(
    bar: Bounds<Pixels>,
    axis: Axis,
    reach: &Reach,
    front: gpui::Hsla,
    window: &mut Window,
) {
    let height = f32::from(bar.size.along(axis));
    let Some((top, long)) = thumb(reach, height) else { return };
    // `down` is along the bar, and `across` from its inner edge.
    let at = |across: f32, down: f32| match axis {
        Axis::Vertical => bar.origin + point(px(across), px(down)),
        Axis::Horizontal => bar.origin + point(px(down), px(across)),
    };
    let left = (BAR - THUMB) / 2.;
    let handle = Bounds::from_corners(at(left, top), at(left + THUMB, top + long));
    window.paint_quad(fill(handle, front).corner_radii(px(THUMB / 2.)));
    // From the end to an arrow's point, and to where it's as wide as the handle.
    for (end, way) in [(0., 1.), (height, -1.)] {
        let mut arrow = PathBuilder::fill();
        arrow.move_to(at(left + THUMB / 2., end + 4. * way));
        arrow.line_to(at(left + THUMB, end + 7. * way));
        arrow.line_to(at(left, end + 7. * way));
        arrow.close();
        if let Ok(arrow) = arrow.build() {
            window.paint_path(arrow, front);
        }
    }
}

/// `content` and the bar beside it. `content` draws itself as far down as `source` says, and cuts off the rest.
pub fn around<S: Scrolled>(
    id: &'static str,
    source: &S,
    bar: Bar,
    content: impl IntoElement + Styled,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    along(id.into(), Axis::Vertical, source, bar, content, window, cx)
}

/// Likewise, with the bar under it.
pub fn across<S: Scrolled>(
    id: &'static str,
    source: &S,
    bar: Bar,
    content: impl IntoElement + Styled,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    along(id.into(), Axis::Horizontal, source, bar, content, window, cx)
}

fn along<S: Scrolled>(
    id: ElementId,
    axis: Axis,
    source: &S,
    bar: Bar,
    content: impl IntoElement + Styled,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let start = |_: &mut Window, _: &mut Context<Scrolling<S>>| Scrolling {
        source: source.clone(),
        axis,
        glide: None,
        held: None,
        pointer: Point::default(),
        bar: Bounds::default(),
        has_bar: false,
    };
    let state = window.use_keyed_state((id.clone(), "scrolling"), cx, start);
    state.update(cx, |state, cx| {
        state.source = source.clone();
        state.move_on(window, cx);
    });
    let (placed, keys) = (state.clone(), state.clone());
    let front = match bar {
        Bar::Side => cx.side_colours().border_light,
        Bar::Page | Bar::Hidden => cx.colours().border_light,
    };
    let over = canvas(
        move |bounds, window, cx| {
            placed.update(cx, |state, cx| state.placed(bounds, bar, cx));
            let (bar, has_bar) = (placed.read(cx).bar, placed.read(cx).has_bar);
            let all = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            let bar =
                has_bar.then(|| window.insert_hitbox(bar, HitboxBehavior::BlockMouseExceptScroll));
            (all, bar)
        },
        {
            let state = state.clone();
            move |_, (all, bar): (Hitbox, Option<Hitbox>), window, cx| {
                if let Some(bar) = &bar {
                    let reach = state.read(cx).source.reach(cx);
                    paint_bar(bar.bounds, axis, &reach, colour(front), window);
                }
                listen(&state, all, bar, window);
            }
        },
    );
    div()
        .id(id)
        .relative()
        .min_h_0()
        .flex()
        .on_key_down(move |event, _, cx| keys.update(cx, |state, cx| state.key(event, cx)))
        .when(state.read(cx).has_bar, |it| match axis {
            Axis::Vertical => it.pr(px(BAR)),
            Axis::Horizontal => it.pb(px(BAR)),
        })
        .child(content.flex_1().min_w_0())
        .child(over.absolute().top_0().left_0().size_full())
}

fn listen<S: Scrolled>(
    state: &Entity<Scrolling<S>>,
    all: Hitbox,
    bar: Option<Hitbox>,
    window: &mut Window,
) {
    // On the way down, before the toolkit's own. What's inside this one was drawn before it, and hears it first.
    let wheeled = state.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && all.should_handle_scroll(window)
            && wheeled.update(cx, |state, cx| state.wheel(event, cx))
        {
            cx.stop_propagation();
        }
    });
    let pressed = state.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && event.button == MouseButton::Left
            && bar.as_ref().is_some_and(|bar| bar.is_hovered(window))
        {
            // Whoever has the keyboard keeps it.
            window.prevent_default();
            cx.stop_propagation();
            pressed.update(cx, |state, cx| state.press(event, cx));
        }
    });
    let dragged = state.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && dragged.read(cx).held.is_some() {
            cx.stop_propagation();
            dragged.update(cx, |state, cx| state.drag(event, cx));
        }
    });
    let let_go = state.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            let_go.update(cx, |state, _| state.held = None);
        }
    });
}

/// `content`, as long as it is.
pub fn scrolls(
    id: &'static str,
    handle: &ScrollHandle,
    bar: Bar,
    content: Stateful<Div>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    // Hidden: the toolkit moves it as the handle says, but leaves the wheel to us.
    around(id, handle, bar, content.overflow_hidden().track_scroll(handle), window, cx)
}

/// No further than it takes to see all of a row, by its number. Nothing until it's been drawn. The toolkit's own
/// `scroll_to_item` does nothing here: it's only for what scrolls by itself, and [`scrolls`] does that.
pub fn show_row(handle: &ScrollHandle, row: usize) {
    let Some(it) = handle.bounds_for_item(row) else { return };
    let (seen, mut offset) = (handle.bounds(), handle.offset());
    if it.top() + offset.y < seen.top() {
        offset.y = seen.top() - it.top();
    } else if it.bottom() + offset.y > seen.bottom() {
        offset.y = seen.bottom() - it.bottom();
    }
    handle.set_offset(offset);
}

/// The same for what's beside each other, in [`sideways`].
pub fn show_across(handle: &ScrollHandle, item: usize) {
    let Some(it) = handle.bounds_for_item(item) else { return };
    let (seen, mut offset) = (handle.bounds(), handle.offset());
    if it.left() + offset.x < seen.left() {
        offset.x = seen.left() - it.left();
    } else if it.right() + offset.x > seen.right() {
        offset.x = seen.right() - it.right();
    }
    handle.set_offset(offset);
}

/// `content`, as wide as it is, and the bar under it.
pub fn sideways(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    content: Stateful<Div>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let content = content.overflow_hidden().track_scroll(handle);
    let source = Sideways(handle.clone());
    along(id.into(), Axis::Horizontal, &source, Bar::Page, content, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measured in Chrome 158, with `scrollbar-width: thin`.
    #[test]
    fn the_handle_is_where_chromes_is() {
        let at = |length: f32, at: f32| {
            let reach = Reach { at: px(at), furthest: px(length - 400.), seen: px(400.) };
            let (top, long) = thumb(&reach, 400.).unwrap();
            (top.round(), (top + long).round())
        };
        assert_eq!(at(600., 0.), (12., 263.));
        assert_eq!(at(401., 0.), (12., 387.));
        assert_eq!(at(40_000., 0.), (12., 23.));
        assert_eq!(at(4000., 3600.).1, 388.);
        assert_eq!(thumb(&Reach { seen: px(400.), ..Reach::default() }, 400.), None);
        let reach = Reach { at: px(0.), furthest: px(100.), seen: px(20.) };
        assert_eq!(thumb(&reach, 20.), None);
    }

    /// Measured there too: one notch, by the milliseconds.
    #[test]
    fn a_notch_glides_as_chromes() {
        let start = Instant::now();
        let glide = Glide::new(120., 0., start);
        let after = |ms| start + Duration::from_millis(ms);
        for (ms, there) in [(33, 7.), (66, 28.), (100, 60.), (133, 92.), (166, 113.), (200, 120.)] {
            let now = glide.at(after(ms));
            assert!((now - there).abs() < 4., "{ms}: {now}");
        }
        // A second one goes on at the same speed.
        let now = after(100);
        let next = Glide::new(180., glide.speed(now), now);
        let (before, then) = (glide.speed(now), next.speed(now));
        assert!((before - then).abs() < before * 0.1, "{before} {then}");
        assert!(Glide::new(2000., 0., start).lasts == 0.1);
    }
}
