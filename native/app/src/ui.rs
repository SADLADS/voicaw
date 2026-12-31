//! The small pieces everything on screen is made of.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyView, App, Bounds, BoxShadow, Context, DispatchPhase, Div, ElementId, FontWeight,
    HighlightStyle, HitboxBehavior, Hsla, MouseMoveEvent, Pixels, Render, RenderImage, Role,
    ScrollDelta, ScrollEvent, SharedString, Stateful, StyledText, Svg, Window, canvas, div, point,
    prelude::*, px, relative, rgba, svg,
};
use image::{Frame, RgbaImage};
use voicaw_client::emoji::emoji_ranges;
use voicaw_client::i18n::Piece;
use voicaw_client::theme::{Colour, Colours, RADIUS_SM, TEXT_MD, TEXT_SM};

use crate::assets::{EMOJI_FONT, FONT};
use crate::look::Looks;
use crate::named::Named;

/// How big it is where nothing says otherwise.
pub const TEXT: f32 = 16.;
/// Of the wheel, which comes in lines.
const LINE: f32 = 40.;

/// Text, with its emoji as Twemoji whatever the system's look like.
pub fn text(content: impl Into<SharedString>) -> StyledText {
    let content = content.into();
    let emoji: Vec<_> = emoji_ranges(&content).collect();
    if emoji.is_empty() {
        return StyledText::new(content);
    }
    // The font only changes for whole runs of text, and the empty highlights are what splits it
    // into runs there (GPUI 0.3, `apply_font_family_overrides`).
    StyledText::new(content)
        .with_highlights(emoji.iter().map(|at| (at.clone(), HighlightStyle::default())))
        .with_font_family_overrides(emoji.into_iter().map(|at| (at, EMOJI_FONT.into())))
}

/// Words of which those with a tag are bold, and in `shade`.
pub fn with_bold(pieces: &[Piece], weight: FontWeight, shade: Option<Hsla>) -> StyledText {
    let (mut words, mut looks, mut emoji) = (String::new(), Vec::new(), Vec::new());
    for piece in pieces {
        let start = words.len();
        words.push_str(&piece.text);
        let look = match piece.tag {
            Some(_) => HighlightStyle {
                font_weight: Some(weight),
                color: shade,
                ..HighlightStyle::default()
            },
            None => HighlightStyle::default(),
        };
        let mut from = start;
        for one in emoji_ranges(&piece.text) {
            let one = start + one.start..start + one.end;
            looks.extend([(from..one.start, look), (one.clone(), look)]);
            from = one.end;
            emoji.push((one, EMOJI_FONT.into()));
        }
        looks.push((from..words.len(), look));
    }
    looks.retain(|(range, _)| !range.is_empty());
    StyledText::new(words).with_highlights(looks).with_font_family_overrides(emoji)
}

/// An icon (a constant from `assets::icon`), in the colour and size it's given.
pub fn icon(path: &'static str) -> Svg {
    svg().path(path).flex_none()
}

pub fn colour(colour: Colour) -> Hsla {
    rgba(colour.0).into()
}

/// As [`image`] wants it: blue first instead of red.
pub fn turned(mut image: RgbaImage) -> RgbaImage {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    image
}

/// Pixels for the screen: rows from the top, each blue, green, red and how solid it is. None if they aren't
/// as many as that.
pub fn image(pixels: Vec<u8>, width: u32, height: u32) -> Option<Arc<RenderImage>> {
    let image = RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

/// `--vc-elevation-2`: what lies over the page.
pub fn lifted(colours: &Colours) -> Vec<BoxShadow> {
    vec![falls(colours.shadow, 1., 3.), falls(colours.popup_shadow, 12., 32.)]
}

/// How many times larger something gets by the wheel, or two fingers on a touchpad.
pub fn zooms(event: &ScrollEvent) -> f32 {
    // Down is less than nothing here, and more in a browser.
    let by = match event.delta {
        ScrollDelta::Lines(by) => by.y * LINE,
        ScrollDelta::Pixels(by) => by.y.into(),
    };
    (by * if event.modifiers.control { 0.01 } else { 0.002 }).exp()
}

/// A shadow, so far down. `blur` is a style sheet's, which is twice what's asked for here.
pub fn falls(shade: Colour, down: f32, blur: f32) -> BoxShadow {
    BoxShadow {
        color: colour(shade),
        offset: point(px(0.), px(down)),
        blur_radius: px(blur / 2.),
        spread_radius: px(0.),
        inset: false,
    }
}

/// `--vc-ease-out`.
pub fn ease_out(time: f32) -> f32 {
    ease([0.23, 1., 0.32, 1.], time)
}

/// CSS's `cubic-bezier`.
pub fn ease([x1, y1, x2, y2]: [f32; 4], time: f32) -> f32 {
    let bezier = |one: f32, two: f32, at: f32| {
        let rest = 1. - at;
        3. * rest * rest * at * one + 3. * rest * at * at * two + at * at * at
    };
    // Where along the curve that time is, by halves: near enough for a pixel.
    let (mut low, mut high) = (0., 1.);
    for _ in 0..12 {
        let middle = (low + high) / 2.;
        if bezier(x1, x2, middle) < time { low = middle } else { high = middle }
    }
    bezier(y1, y2, (low + high) / 2.)
}

/// How something moves to where it's to be, as CSS's `transition`.
#[derive(Clone, Copy)]
pub struct Moves {
    pub lasts: Duration,
    pub ease: [f32; 4],
}

struct Moving {
    from: f32,
    to: f32,
    since: Instant,
}

/// Where it is by now, on its way to `to`. Drawn again until it's there.
pub fn moving(
    id: impl Into<ElementId>,
    to: f32,
    moves: Moves,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    // Long there already.
    let start = |_: &mut Window, _: &mut Context<Moving>| {
        let now = Instant::now();
        Moving { from: to, to, since: now.checked_sub(moves.lasts).unwrap_or(now) }
    };
    let state = window.use_keyed_state(id, cx, start);
    let is_still = cx.reduce_motion();
    let (at, is_there) = state.update(cx, |state, _| {
        let at = |state: &Moving| {
            let gone = state.since.elapsed().as_secs_f32() / moves.lasts.as_secs_f32();
            if gone >= 1. || is_still {
                return state.to;
            }
            state.from + (state.to - state.from) * ease(moves.ease, gone)
        };
        if state.to != to {
            *state = Moving { from: at(state), to, since: Instant::now() };
        }
        (at(state), is_still || state.since.elapsed() >= moves.lasts)
    });
    if !is_there {
        window.request_animation_frame();
    }
    at
}

/// What went wrong with what's on a form or a dialog (`.error-msg`).
pub fn trouble(words: SharedString, cx: &App) -> Stateful<Div> {
    trouble_with(None, words, cx)
}

/// `title`: what didn't happen.
pub fn trouble_with(title: Option<SharedString>, words: SharedString, cx: &App) -> Stateful<Div> {
    let colours = cx.colours();
    let sign = icon(crate::assets::icon::TRIANGLE_EXCLAMATION)
        .size(px(14.))
        .mt(px(2.))
        .text_color(colour(colours.danger_text));
    let why = div()
        .when(title.is_some(), |it| it.text_color(colour(colours.fg_muted)))
        .child(text(words.clone()));
    let title = title.map(|title| div().font_weight(gpui::FontWeight::SEMIBOLD).child(text(title)));
    div()
        .id("trouble")
        .named("trouble")
        .role(Role::Alert)
        .aria_label(words)
        .flex()
        .items_start()
        .gap(px(8.))
        .mt(px(8.))
        .py(px(8.))
        .px(px(10.))
        .border_l(px(3.))
        .border_color(colour(colours.danger))
        .rounded(px(RADIUS_SM))
        .bg(colour(colours.danger_soft))
        .text_color(colour(colours.fg))
        .text_size(px(TEXT_MD))
        .line_height(relative(1.45))
        .child(sign)
        .child(div().flex_1().min_w_0().children(title).child(why))
}

/// What a button without words says of itself when the pointer rests on it: `.tooltip(tip(...))`.
pub fn tip(words: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let words = words.into();
    move |window, cx| {
        let is_behind = crate::frame::is_just_covered(window, cx);
        cx.new(|_| Tip((!is_behind).then(|| words.clone()))).into()
    }
}

/// Nothing for what something was just opened over.
struct Tip(Option<SharedString>);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(words) = self.0.clone() else { return gpui::Empty.into_any_element() };
        let colours = cx.colours();
        div()
            .named("tip")
            .max_w(px(320.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(colour(colours.border_dark))
            .bg(colour(colours.popup))
            .shadow(lifted(colours))
            .text_color(colour(colours.fg))
            .text_size(px(TEXT_SM))
            .font_family(FONT)
            .child(text(words))
            .into_any_element()
    }
}

/// Inside something: `place` is where that is.
pub fn placed(place: &Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement + use<> {
    let place = place.clone();
    canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| {}).absolute().inset_0()
}

/// Inside what looks different under the pointer, where things scroll: GPUI only hears of the pointer leaving what it was
/// moved onto, not what was scrolled under it.
pub fn under_pointer() -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        |_, area, window, _| {
            let (was, view) = (area.is_hovered(window), window.current_view());
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && area.is_hovered(window) != was {
                    cx.notify(view);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_as_the_stylesheet_does() {
        assert!(ease_out(0.) < 0.01 && ease_out(1.) > 0.99);
        let quarter = ease_out(0.25);
        assert!((0.7..0.85).contains(&quarter), "{quarter}");
    }
}
