//! A guild's picture (`GuildIcon.jsx`), or, if it has none or it doesn't load, its initials.

use gpui::{AnyElement, FontWeight, Hsla, ObjectFit, StyledImage, div, img, prelude::*, px};
use voicaw_client::guilds::Guild;

use crate::pictures::{Small, small};
use crate::ui::text;

/// How it's drawn in one place.
#[derive(Clone, Copy)]
pub struct Look {
    pub side: f32,
    pub corner: f32,
    /// How large the initials are.
    pub letters: f32,
    /// Of the initials, and what's behind them.
    pub shades: (Hsla, Hsla),
}

/// `store`: where the server's files are, empty until it's known.
pub fn guild_icon(guild: &Guild, look: Look, store: &str) -> AnyElement {
    let (side, corner) = (px(look.side), px(look.corner));
    let initials = {
        let initials = guild.initials();
        move || {
            div()
                .flex_none()
                .size(side)
                .rounded(corner)
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .text_color(look.shades.0)
                .bg(look.shades.1)
                .text_size(px(look.letters))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text(initials.clone()))
                .into_any_element()
        }
    };
    if guild.icon_version == 0 || store.is_empty() {
        return initials();
    }
    let address = format!("{store}/guild-icons/{}?v={}", guild.id, guild.icon_version);
    img(small(Small::Stored(address), side))
        .flex_none()
        .size(side)
        .rounded(corner)
        .object_fit(ObjectFit::Cover)
        .with_fallback(initials)
        .into_any_element()
}
