//! What's beside a channel in the member list's place (`.thread-pane` in `guilds.css`): a thread, or what's written in a voice
//! channel.

use gpui::{App, Div, FontWeight, Role, SharedString, Stateful, div, prelude::*, px, relative};
use voicaw_client::theme::HEADER_HEIGHT;

use crate::assets::icon;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{TEXT, colour, icon, text};

/// Of a button in its header.
pub const SIDE: f32 = 30.;
/// Of the line under its name.
pub const UNDER: f32 = 12.;
/// How far that's in from the name, if it's only words.
pub const INDENT: f32 = 5.;

/// As wide as it is beside a channel.
pub fn beside(it: Stateful<Div>, cx: &App) -> Stateful<Div> {
    let colours = cx.colours();
    it.flex_none()
        .w(relative(0.45))
        .max_w(px(420.))
        .min_w(px(300.))
        .bg(colour(colours.bg_subtle))
        .border_l_1()
        .border_color(colour(colours.border_dark))
}

/// Its header, for its buttons to follow. `id`: what the name's called. `under`: the line under that.
pub fn header(
    path: &'static str,
    (id, name): (&'static str, SharedString),
    under: impl IntoElement,
    cx: &App,
) -> Div {
    let colours = cx.colours();
    let sign = icon(path).size(px(TEXT * icon::wide(path))).text_color(colour(colours.fg_muted));
    // As wide as every icon's box.
    let sign = div().flex_none().w(px(TEXT * 1.25)).flex().justify_center().child(sign);
    let name = div()
        .id(id)
        .named(id)
        .role(Role::Heading)
        .aria_level(5)
        .aria_label(name.clone())
        .max_w_full()
        .truncate()
        .text_size(px(15.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .child(text(name));
    let title = div().flex_1().min_w_0().flex().flex_col().items_start().child(name).child(under);
    div()
        .flex_none()
        .min_h(px(HEADER_HEIGHT))
        .px(px(10.))
        .py(px(6.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(colour(colours.border_dark))
        .child(sign)
        .child(title)
}
