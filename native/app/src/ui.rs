//! The small pieces everything on screen is made of.

use std::sync::Arc;

use gpui::{
    AnyView, App, BoxShadow, Context, HighlightStyle, Hsla, Render, RenderImage, SharedString,
    StyledText, Svg, Window, div, point, prelude::*, px, rgba, svg,
};
use image::{Frame, RgbaImage};
use voicaw_client::emoji::emoji_ranges;
use voicaw_client::theme::{Colour, Colours, RADIUS_SM, TEXT_SM};

use crate::assets::{EMOJI_FONT, FONT};
use crate::look::Looks;
use crate::named::Named;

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

/// An icon (a constant from `assets::icon`), in the colour and size it's given.
pub fn icon(path: &'static str) -> Svg {
    svg().path(path).flex_none()
}

pub fn colour(colour: Colour) -> Hsla {
    rgba(colour.0).into()
}

/// Pixels for the screen: rows from the top, each blue, green, red and how solid it is. None if they aren't
/// as many as that.
pub fn image(pixels: Vec<u8>, width: u32, height: u32) -> Option<Arc<RenderImage>> {
    let image = RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

/// `--vc-elevation-2`: what lies over the page.
pub fn lifted(colours: &Colours) -> Vec<BoxShadow> {
    let shadow = |shade, down: f32, blur: f32| BoxShadow {
        color: colour(shade),
        offset: point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    };
    vec![shadow(colours.shadow, 1., 3.), shadow(colours.popup_shadow, 12., 32.)]
}

/// `--vc-ease-out`: `cubic-bezier(0.23, 1, 0.32, 1)`.
pub fn ease_out(time: f32) -> f32 {
    let bezier = |one: f32, two: f32, at: f32| {
        let rest = 1. - at;
        3. * rest * rest * at * one + 3. * rest * at * at * two + at * at * at
    };
    // Where along the curve that time is, by halves: near enough for a pixel.
    let (mut low, mut high) = (0., 1.);
    for _ in 0..12 {
        let middle = (low + high) / 2.;
        if bezier(0.23, 0.32, middle) < time { low = middle } else { high = middle }
    }
    bezier(1., 1., (low + high) / 2.)
}

/// What a button without words says of itself when the pointer rests on it: `.tooltip(tip(...))`.
pub fn tip(words: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let words = words.into();
    move |_, cx| cx.new(|_| Tip(words.clone())).into()
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .child(text(self.0.clone()))
    }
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
