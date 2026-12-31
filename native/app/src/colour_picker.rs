//! Any colour (`<input type="color">`, for which a browser has a window of its own): how strong and how light it is in a square,
//! which one in a bar under it, or as `#rrggbb`.

use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Entity, EventEmitter, FocusHandle, Hsla,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    Role, SharedString, Window, black, canvas, div, linear_color_stop, linear_gradient, prelude::*,
    px, rgb, white,
};
use voicaw_client::editor::{Editor, Field};
use voicaw_client::theme::RADIUS_SM;

use crate::button::ring;
use crate::form::{framed_on_dialog, small_field};
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;

const WIDTH: f32 = 232.;
const HEIGHT: f32 = 120.;
const BAR: f32 = 14.;
const THUMB: f32 = 14.;

/// Each part of it from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mixed {
    hue: f32,
    /// How strong it is.
    strength: f32,
    light: f32,
}

impl Mixed {
    fn of(colour: u32) -> Self {
        let part = |shift: u32| ((colour >> shift) & 0xff) as f32 / 255.;
        let (red, green, blue) = (part(16), part(8), part(0));
        let light = red.max(green).max(blue);
        let range = light - red.min(green).min(blue);
        let sixth = if range == 0. {
            0.
        } else if light == red {
            ((green - blue) / range).rem_euclid(6.)
        } else if light == green {
            (blue - red) / range + 2.
        } else {
            (red - green) / range + 4.
        };
        let strength = if light == 0. { 0. } else { range / light };
        Self { hue: sixth / 6., strength, light }
    }

    fn colour(self) -> u32 {
        let part = |from: f32| {
            let at = (from + self.hue * 6.).rem_euclid(6.);
            let less = self.strength * at.min(4. - at).clamp(0., 1.);
            (self.light * (1. - less) * 255.).round() as u32
        };
        part(5.) << 16 | part(3.) << 8 | part(1.)
    }
}

/// `#e74c3c`, with or without the `#`.
fn read(text: &str) -> Option<u32> {
    let digits = text.trim().trim_start_matches('#');
    let is_one = digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit());
    is_one.then(|| u32::from_str_radix(digits, 16).ok())?
}

pub fn written(colour: u32) -> String {
    format!("#{colour:06x}")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Square,
    Bar,
}

/// Another colour, 0xRRGGBB.
pub struct Chosen(pub u32);

pub struct ColourPicker {
    now: Mixed,
    held: Option<Part>,
    code: Entity<MessageBox>,
    square: FocusHandle,
    bar: FocusHandle,
}

impl EventEmitter<Chosen> for ColourPicker {}

impl ColourPicker {
    pub fn new(
        label: SharedString,
        colour: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let code = small_field(Field::Line, label, "#rrggbb", Some(7), window, cx);
        code.update(cx, |code, cx| {
            code.edit(window, cx, |editor| editor.type_text(&written(colour)));
        });
        cx.subscribe(&code, |this, code, event, cx| {
            if !matches!(event, BoxEvent::Changed { edited: true }) {
                return;
            }
            let read = read(code.read(cx).editor().text());
            if let Some(colour) = read.filter(|colour| *colour != this.now.colour()) {
                this.now = Mixed::of(colour);
                cx.emit(Chosen(colour));
                cx.notify();
            }
        })
        .detach();
        let handle = || cx.focus_handle().tab_stop(true);
        let (square, bar) = (handle(), handle());
        Self { now: Mixed::of(colour), held: None, code, square, bar }
    }

    /// It was chosen elsewhere.
    pub fn show(&mut self, colour: u32, window: &Window, cx: &mut Context<Self>) {
        if self.now.colour() != colour {
            self.now = Mixed::of(colour);
            self.write(window, cx);
        }
    }

    fn write(&self, window: &Window, cx: &mut Context<Self>) {
        let written = written(self.now.colour());
        self.code.update(cx, |code, cx| {
            code.edit(window, cx, |editor: &mut Editor| {
                editor.select_all();
                editor.type_text(&written);
            });
        });
        cx.notify();
    }

    fn mix(&mut self, now: Mixed, window: &Window, cx: &mut Context<Self>) {
        if self.now != now {
            self.now = now;
            self.write(window, cx);
            cx.emit(Chosen(now.colour()));
        }
    }

    fn drag(
        &mut self,
        part: Part,
        to: Point<Pixels>,
        on: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let across = ((to.x - on.left()) / on.size.width).clamp(0., 1.);
        let down = ((to.y - on.top()) / on.size.height).clamp(0., 1.);
        let now = match part {
            Part::Square => Mixed { strength: across, light: 1. - down, ..self.now },
            // The end is the start again.
            Part::Bar => Mixed { hue: across.min(0.999), ..self.now },
        };
        self.mix(now, window, cx);
    }

    fn on_key(
        &mut self,
        part: Part,
        key: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step = if key.keystroke.modifiers.shift { 0.1 } else { 0.01 };
        let (across, up) = match key.keystroke.key.as_str() {
            "left" => (-step, 0.),
            "right" => (step, 0.),
            "up" => (0., step),
            "down" => (0., -step),
            _ => return,
        };
        cx.stop_propagation();
        let moved = |from: f32, by: f32| (from + by).clamp(0., 1.);
        let now = match part {
            Part::Square => Mixed {
                strength: moved(self.now.strength, across),
                light: moved(self.now.light, up),
                ..self.now
            },
            Part::Bar => Mixed { hue: moved(self.now.hue, across + up).min(0.999), ..self.now },
        };
        self.mix(now, window, cx);
    }

    /// Hears the mouse from when it's pressed on it, outside of it too.
    fn hears(&self, part: Part, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let focus = if part == Part::Square { self.square.clone() } else { self.bar.clone() };
        let listen = move |on: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let (pressed, moved, let_go) = (this.clone(), this.clone(), this);
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let is_here = event.button == MouseButton::Left && on.contains(&event.position);
                if phase == DispatchPhase::Bubble && is_here {
                    window.prevent_default();
                    window.focus(&focus, cx);
                    pressed.update(cx, |this, cx| {
                        this.held = Some(part);
                        this.drag(part, event.position, on, window, cx);
                    });
                }
            });
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && moved.read(cx).held == Some(part) {
                    moved.update(cx, |this, cx| this.drag(part, event.position, on, window, cx));
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    let_go.update(cx, |this, _| this.held = None);
                }
            });
        };
        canvas(|_, _, _| {}, listen).absolute().inset_0()
    }
}

/// What's dragged, its middle at a part of the way across and down.
fn thumb(across: f32, down: f32, shade: u32) -> AnyElement {
    let from = px(-THUMB / 2.);
    div()
        .absolute()
        .left(gpui::relative(across))
        .top(gpui::relative(down))
        .child(
            div()
                .absolute()
                .left(from)
                .top(from)
                .size(px(THUMB))
                .rounded_full()
                .border_2()
                .border_color(white())
                .bg(rgb(shade))
                .shadow_sm(),
        )
        .into_any_element()
}

fn fades(angle: f32, from: Hsla, to: Hsla) -> impl IntoElement {
    let over = linear_gradient(angle, linear_color_stop(from, 0.), linear_color_stop(to, 1.));
    div().absolute().inset_0().rounded(px(RADIUS_SM)).bg(over)
}

impl Render for ColourPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Mixed { hue, strength, light } = self.now;
        let pure = |hue: f32| Mixed { hue, strength: 1., light: 1. }.colour();
        let square = div()
            .id("colour-square")
            .named("colour-square")
            .role(Role::ColorWell)
            .aria_label(written(self.now.colour()))
            .track_focus(&self.square)
            .on_key_down(cx.listener(|this, key, window, cx| {
                this.on_key(Part::Square, key, window, cx);
            }))
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .rounded(px(RADIUS_SM))
            .cursor_pointer()
            .bg(rgb(pure(hue)))
            .child(fades(90., white(), white().opacity(0.)))
            .child(fades(0., black(), black().opacity(0.)))
            .child(self.hears(Part::Square, cx))
            .child(thumb(strength, 1. - light, self.now.colour()))
            .children(ring(&self.square, RADIUS_SM, 0., window, cx));
        let sixths = (0..6_u8).map(|sixth| {
            let at = |sixth: u8| Hsla::from(rgb(pure(f32::from(sixth) / 6.)));
            let (from, to) = (at(sixth), at(sixth + 1));
            let across =
                linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.));
            div()
                .flex_1()
                .h_full()
                .bg(across)
                .when(sixth == 0, |it| it.rounded_l(px(BAR / 2.)))
                .when(sixth == 5, |it| it.rounded_r(px(BAR / 2.)))
        });
        let bar = div()
            .id("colour-bar")
            .named("colour-bar")
            .role(Role::Slider)
            .aria_label(written(pure(hue)))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(360.)
            .aria_numeric_value(f64::from(hue * 360.))
            .track_focus(&self.bar)
            .on_key_down(cx.listener(|this, key, window, cx| {
                this.on_key(Part::Bar, key, window, cx);
            }))
            .relative()
            .w(px(WIDTH))
            .h(px(BAR))
            .flex()
            .cursor_pointer()
            .children(sixths)
            .child(self.hears(Part::Bar, cx))
            .child(thumb(hue, 0.5, pure(hue)))
            .children(ring(&self.bar, BAR / 2., 0., window, cx));
        let code = framed_on_dialog(&self.code, window, cx).w(px(100.)).named("colour-code");
        div().flex().flex_col().gap(px(10.)).child(square).child(bar).child(code)
    }
}

#[cfg(test)]
mod tests {
    use voicaw_client::permissions::SWATCHES;

    use super::*;

    #[test]
    fn a_colour_is_the_same_after_it_was_taken_apart() {
        for colour in SWATCHES.into_iter().chain([0, 0xff_ffff, 0xff_0000, 0x12_34_56, 0x00_00_01])
        {
            assert_eq!(Mixed::of(colour).colour(), colour, "{colour:06x}");
        }
        let green = Mixed { hue: 1. / 3., strength: 1., light: 1. };
        assert_eq!((green.colour(), Mixed::of(0x00_ff_00)), (0x00_ff_00, green));
    }

    #[test]
    fn its_code_is_read_as_its_written() {
        assert_eq!(read(&written(0x0a_0b_0c)), Some(0x0a_0b_0c));
        assert_eq!((read(" E74C3C "), read("#e74c3")), (Some(0xe7_4c_3c), None));
        assert_eq!((read("+74c3c"), read("red"), read("")), (None, None, None));
    }
}
