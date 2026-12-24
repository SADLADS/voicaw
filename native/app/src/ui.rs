//! The small pieces everything on screen is made of.

use gpui::{HighlightStyle, Hsla, SharedString, StyledText, Svg, prelude::*, rgba, svg};
use voicaw_client::{emoji::emoji_ranges, theme::Colour};

use crate::assets::EMOJI_FONT;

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
        .with_highlights(
            emoji
                .iter()
                .map(|at| (at.clone(), HighlightStyle::default())),
        )
        .with_font_family_overrides(emoji.into_iter().map(|at| (at, EMOJI_FONT.into())))
}

/// An icon (a constant from `assets::icon`), in the colour and size it's given.
pub fn icon(path: &'static str) -> Svg {
    svg().path(path).flex_none()
}

pub fn colour(colour: Colour) -> Hsla {
    rgba(colour.0).into()
}
