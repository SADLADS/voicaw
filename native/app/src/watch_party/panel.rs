//! Watch Together on a voice channel's page (`WatchPartyPanel.jsx`): the player's place, and beside it what's on.

use gpui::{
    App, ClickEvent, Div, Entity, Pixels, Role, SharedString, Size, Stateful, Window, div,
    prelude::*, px,
};
use voicaw_client::permissions::Permissions;
use voicaw_client::watch_party::Party;

use super::player::{CONTROLS, ROUND};
use super::{Side, Spot, WatchParty};
use crate::assets::icon;
use crate::calling::controls::sign;
use crate::calling::streams::small_button;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, text};

/// Around it, and between its two halves.
const AROUND: f32 = 12.;
const SIDE: f32 = 300.;
/// No wider than this, what's on is under the player.
const NARROW: f32 = 720.;
/// Then the window has this much left for everything else.
const LEFT: f32 = 420.;

pub(super) fn title(title: Option<&String>, cx: &App) -> SharedString {
    title.map_or_else(|| cx.t("voice.watchParty.untitled"), |title| title.clone().into())
}

/// Over the page of a channel that we aren't in.
pub fn banner(party: &Party, cx: &App) -> Div {
    let title = title(party.current.title.as_ref(), cx);
    div()
        .named("party-banner")
        .flex_none()
        .mt(px(AROUND))
        .mx(px(AROUND))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(6.))
        .bg(colour(cx.colours().accent_soft))
        .flex()
        .items_center()
        .gap(px(4.))
        .child(sign(icon::CLAPPERBOARD, 16.).text_color(colour(cx.colours().fg)).flex_none())
        .child(text(cx.t_with("voice.watchParty.watchingNow", &[("title", &title)])))
}

/// Where the player would be, while it has a window.
fn popped_out(place: Div, watch: &Entity<WatchParty>, window: &mut Window, cx: &mut App) -> Div {
    let watch = watch.clone();
    let press = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        watch.update(cx, |watch, cx| watch.set_in_window(false, cx));
    };
    let back = small_button("bring-party-back", cx.t("voice.watchParty.bringBack"), window, cx);
    place
        .p(px(16.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .text_center()
        .text_color(colour(cx.colours().fg_muted))
        .child(text(cx.t("voice.watchParty.poppedOut")))
        .child(back.on_click(press))
}

/// All of it, in this much room.
pub fn shows(
    (watch, side): (&Entity<WatchParty>, &Entity<Side>),
    (channel, may): (i64, Permissions),
    room: Size<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let party = watch.read(cx).party(channel).cloned();
    let player = watch.read(cx).player().cloned();
    let is_narrow = room.width <= px(NARROW);
    let inside = f32::from(room.width) - 2. * AROUND;
    let colours = cx.colours();
    let place = div().rounded(px(ROUND)).bg(colour(colours.bg_subtle));
    let high = f32::from(window.viewport_size().height);
    let widest = ((high - LEFT) * 16. / 9.).max(0.);
    let large = match &party {
        Some(_) => {
            let (wide, most) = match is_narrow {
                true => (inside.min(widest), f32::INFINITY),
                false => (inside - AROUND - SIDE, f32::from(room.height) - AROUND - CONTROLS),
            };
            let stage = (wide * 9. / 16.).min(most).max(0.);
            let place = place.flex_none().w(px(wide)).h(px(stage + CONTROLS));
            if watch.read(cx).spot() == Spot::Window {
                popped_out(place, watch, window, cx)
            } else {
                // Over all of the screen, it isn't here.
                place.children(player.filter(|player| !player.read(cx).is_full()))
            }
        }
        None => {
            let words = match (may.has(Permissions::QUEUE_VIDEOS), side.read(cx).media_server(cx)) {
                (false, _) => cx.t("voice.watchParty.emptyCantAdd"),
                (_, Some(server)) => {
                    cx.t_with("voice.watchParty.media.emptyCanAdd", &[("server", &server.name)])
                }
                _ => cx.t("voice.watchParty.emptyCanAdd"),
            };
            let muted = colour(colours.fg_muted);
            place
                .named("party-empty")
                .map(|it| match is_narrow {
                    true => it.flex_none().w(px(inside.min(widest))),
                    false => it.flex_1().h_full(),
                })
                .p(px(16.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .text_center()
                .text_color(muted)
                .child(sign(icon::CLAPPERBOARD, 32.).text_color(muted))
                .child(div().max_w(px(320.)).child(text(words)))
        }
    };
    let beside = div().child(side.clone());
    div()
        .id("watch-party")
        .named("watch-party")
        .role(Role::Region)
        .aria_label(cx.t("voice.watchParty.title"))
        .size_full()
        .pt(px(AROUND))
        .px(px(AROUND))
        .flex()
        .gap(px(AROUND))
        .text_color(colour(cx.colours().fg))
        .map(|it| match is_narrow {
            true => {
                it.flex_col().items_center().child(large).child(beside.w_full().flex_1().min_h_0())
            }
            false => it.items_start().child(large).child(beside.flex_none().w(px(SIDE)).h_full()),
        })
}
