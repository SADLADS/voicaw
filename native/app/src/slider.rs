//! The browser's own slider (`<input type="range">`).

use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, FocusHandle, HitboxBehavior, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role, SharedString, Window,
    canvas, div, prelude::*, px,
};

use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::colour;

/// What's dragged, and how high the line is.
const THUMB: f32 = 16.;
const LINE: f32 = 8.;

type Change = Rc<dyn Fn(f32, &mut Window, &mut App)>;
type LetGo = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    label: SharedString,
    range: RangeInclusive<f32>,
    /// What an arrow key moves it by.
    step: f32,
    value: f32,
    change: Change,
    let_go: Option<LetGo>,
    focus: Option<FocusHandle>,
    is_disabled: bool,
    line: f32,
}

impl Slider {
    pub fn new(
        id: impl Into<ElementId>,
        label: SharedString,
        range: RangeInclusive<f32>,
        step: f32,
        value: f32,
        change: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label,
            range,
            step,
            value,
            change: Rc::new(change),
            let_go: None,
            focus: None,
            is_disabled: false,
            line: LINE,
        }
    }

    /// One of the caller's, to give it the keyboard. It has its own otherwise.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// What's done once it isn't being moved any more, by the mouse or a key.
    pub fn on_let_go(mut self, let_go: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.let_go = Some(Rc::new(let_go));
        self
    }

    /// Its line half as high.
    pub fn thin(mut self) -> Self {
        self.line = LINE / 2.;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }
}

/// How far the pointer is from the thumb's middle, while it's held.
#[derive(Default)]
struct Held(Option<Pixels>);

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, label, range, step, value, change, let_go: ends, focus, is_disabled, line } =
            self;
        let (least, most) = (*range.start(), *range.end());
        let at = ((value - least) / (most - least)).clamp(0., 1.);
        let focus = focus.unwrap_or_else(|| own_focus(id.clone(), window, cx));
        let focus = focus.tab_stop(!is_disabled);
        let held = window.use_keyed_state((id.clone(), "held"), cx, |_, _| Held::default());
        // The browser's own grey.
        let accent = match is_disabled {
            true => gpui::rgb(0xcb_cbcb).into(),
            false => colour(cx.colours().accent),
        };
        let to = {
            let change = change.clone();
            // Where the thumb's middle should be.
            move |middle: Pixels, on: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                let room = f32::from(on.size.width) - THUMB;
                let at = (f32::from(middle - on.left()) - THUMB / 2.) / room.max(1.);
                change(least + at.clamp(0., 1.) * (most - least), window, cx);
            }
        };
        let hears = {
            let (focus, ends) = (focus.clone(), ends.clone());
            move |on: Bounds<Pixels>, hitbox: gpui::Hitbox, window: &mut Window| {
                let (pressed, dragged, let_go) = (held.clone(), held.clone(), held);
                let (go, drag) = (to.clone(), to);
                let middle = on.left() + px(THUMB / 2.) + (on.size.width - px(THUMB)) * at;
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    let is_here = event.button == MouseButton::Left && hitbox.is_hovered(window);
                    if phase != DispatchPhase::Bubble || !is_here {
                        return;
                    }
                    cx.stop_propagation();
                    window.prevent_default();
                    window.focus(&focus, cx);
                    let off = event.position.x - middle;
                    // Beside the thumb, it comes to the pointer.
                    let off = if off.abs() <= px(THUMB / 2.) { off } else { px(0.) };
                    pressed.update(cx, |it, _| it.0 = Some(off));
                    go(event.position.x - off, on, window, cx);
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(off) = dragged.read(cx).0
                    {
                        drag(event.position.x - off, on, window, cx);
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let_go.update(cx, |it, _| it.0.take()).is_some()
                        && let Some(ends) = &ends
                    {
                        ends(window, cx);
                    }
                });
            }
        };
        let over = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| hears(bounds, hitbox, window),
        );
        // The same in every theme.
        let track = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px((THUMB - line) / 2.))
            .h(px(line))
            .rounded(px(line / 2.))
            .border_1()
            .border_color(gpui::rgb(0xb2_b2b2))
            .bg(gpui::rgb(0xef_efef))
            .when(is_disabled, |it| it.opacity(0.3));
        let thumb = div().absolute().top_0().right(px(-THUMB)).size(px(THUMB));
        let done = div().absolute().left_0().right(px(-THUMB / 2.)).top(px((THUMB - line) / 2.));
        // As wide as the thumb has been moved, out of the room it has.
        let moved = div()
            .relative()
            .w(gpui::relative(at))
            .h_full()
            .child(done.h(px(line)).rounded_l(px(line / 2.)).bg(accent))
            .child(thumb.rounded_full().bg(accent));
        let moved = div().absolute().inset_0().pr(px(THUMB)).child(moved);
        div()
            .id(id.clone())
            .named_as(|| id.to_string())
            .role(Role::Slider)
            .aria_label(label)
            .aria_numeric_value(value.into())
            .aria_min_numeric_value(least.into())
            .aria_max_numeric_value(most.into())
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(THUMB))
            .when(!is_disabled, |it| {
                it.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let page = (most - least) / 10.;
                    let to = match event.keystroke.key.as_str() {
                        "left" | "down" => value - step,
                        "right" | "up" => value + step,
                        "pagedown" => value - page,
                        "pageup" => value + page,
                        "home" => least,
                        "end" => most,
                        _ => return,
                    };
                    cx.stop_propagation();
                    change(to.clamp(least, most), window, cx);
                })
            })
            .when_some(ends.filter(|_| !is_disabled), |it, ends| {
                it.on_key_up(move |_: &KeyUpEvent, window, cx| ends(window, cx))
            })
            .child(track)
            .child(moved)
            .children((!is_disabled).then(|| over.absolute().inset_0()))
            .children(ring(&focus, 3., 0., window, cx))
    }
}
