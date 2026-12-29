//! What people reacted to a message with (`MessageReactions.jsx`): each emoji once, and how many.

use gpui::{App, Div, FontWeight, ObjectFit, Pixels, Role, SharedString, div, img, prelude::*, px};
use voicaw_client::chat::{Reacted, Reaction, reacted};
use voicaw_client::formatted::{What, as_emoji};

use crate::known::Known;
use crate::look::Looks;
use crate::ui::{colour, text};

/// None without any.
pub fn reactions(reactions: &[Reaction], known: &dyn Known, cx: &App) -> Option<Div> {
    let all = reacted(reactions);
    let chips = all.iter().map(|one| chip(one, known, cx));
    (!all.is_empty()).then(|| div().flex().flex_wrap().gap(px(4.)).mt(px(4.)).children(chips))
}

fn chip(of: &Reacted, known: &dyn Known, cx: &App) -> impl IntoElement {
    let colours = cx.colours();
    let is_me = |id: &i64| known.is_me(&id.to_string());
    let name = |id: &i64| match known.person(&id.to_string()) {
        _ if is_me(id) => cx.t("chat.reactions.you").to_string(),
        name => name.unwrap_or_else(|| cx.t("chat.reactions.someone").to_string()),
    };
    let names = of.by.iter().map(name).collect::<Vec<_>>().join(", ");
    let count = of.by.len();
    let label = cx.t_with(
        "chat.reactions.chipLabel",
        &[("emoji", &of.emoji), ("number", &count), ("names", &names)],
    );
    let is_mine = of.by.iter().any(is_me);
    let (edge, behind, words) = if is_mine {
        (colour(colours.accent), colours.accent_soft, colours.accent_text)
    } else {
        (gpui::transparent_black(), colours.bg_elevated, colours.fg_muted)
    };
    div()
        .id(SharedString::from(format!("reaction-{}", of.emoji)))
        .role(Role::Button)
        .aria_label(label)
        .flex()
        .items_center()
        .gap(px(5.))
        .min_h(px(26.))
        .py(px(2.))
        .px(px(8.))
        .border_1()
        .border_color(edge)
        .rounded(px(8.))
        .bg(colour(behind))
        .text_color(colour(words))
        .text_size(px(12.))
        .line_height(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(!is_mine, |it| {
            it.hover(|it| {
                it.border_color(colour(colours.border_light))
                    .bg(colour(colours.bg_elevated_hover))
                    .text_color(colour(colours.fg))
            })
        })
        .child(picture(&of.emoji, px(18.), known))
        .child(div().min_w(px(7.8)).child(text(count.to_string())))
}

/// An emoji by itself, one of those there are or one that somebody added.
pub fn picture(one: &str, side: Pixels, known: &dyn Known) -> Div {
    match as_emoji(one) {
        What::CustomEmoji { id, .. } => {
            div().child(img(known.emoji(&id)).size(side).object_fit(ObjectFit::Contain))
        }
        What::Emoji { text: one, .. } => {
            div().size(side).text_size(side).line_height(side).child(text(one))
        }
        _ => div().child(text(one.to_owned())),
    }
}
