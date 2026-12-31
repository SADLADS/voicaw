//! Watch Together on a voice channel's page (`WatchPartyPanel.jsx`): the player's place, and beside it what's on.

use gpui::{
    App, ClickEvent, Div, Entity, FontWeight, Pixels, Role, ScrollHandle, Size, Stateful, Window,
    div, prelude::*, px, relative,
};
use voicaw_client::permissions::Permissions;
use voicaw_client::watch_party::{Party, clock};

use super::WatchParty;
use super::player::{CONTROLS, ROUND, tool};
use crate::assets::icon;
use crate::calling::controls::sign;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::ui::{colour, text};

/// Around it, and between its two halves.
const AROUND: f32 = 12.;
const SIDE: f32 = 300.;
/// No wider than this, what's on is under the player.
const NARROW: f32 = 720.;
/// Then the window has this much left for everything else.
const LEFT: f32 = 420.;

fn title(party: &Party, cx: &App) -> gpui::SharedString {
    let title = party.current.title.clone();
    title.map_or_else(|| cx.t("voice.watchParty.untitled"), Into::into)
}

/// Over the page of a channel that we aren't in.
pub fn banner(party: &Party, cx: &App) -> Div {
    let title = title(party, cx);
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

/// What's on now.
fn now_watching(party: &Party, home: &Entity<Home>, cx: &App) -> Stateful<Div> {
    let colours = cx.colours();
    let (muted, item) = (colour(colours.fg_muted), &party.current);
    let by = item.added_by.map(|person| {
        let name = home.read(cx).directory().name(person).to_owned();
        cx.t_with("voice.watchParty.addedBy", &[("name", &name)]).to_string()
    });
    let about = [item.author.clone(), item.duration.map(clock), by];
    let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    div()
        .id("party-now")
        .named("party-now")
        .flex_none()
        .px(px(10.))
        .py(px(8.))
        .rounded(px(6.))
        .bg(colour(colours.accent_soft))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::BOLD)
                .text_color(muted)
                .child(text(cx.t("voice.watchParty.nowPlaying").to_uppercase())),
        )
        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(text(title(party, cx))))
        .child(div().truncate().text_size(px(12.8)).text_color(muted).child(text(about)))
}

/// All of it, in this much room. `closes`: it's to go, which it only can while nothing's on.
pub fn shows(
    (watch, home): (&Entity<WatchParty>, &Entity<Home>),
    (channel, may): (i64, Permissions),
    (room, scrolled): (Size<Pixels>, &ScrollHandle),
    closes: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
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
            // Over all of the screen, it isn't here.
            let player = player.filter(|player| !player.read(cx).is_full());
            place.flex_none().w(px(wide)).h(px(stage + CONTROLS)).children(player)
        }
        None => {
            let words = match may.has(Permissions::QUEUE_VIDEOS) {
                true => "voice.watchParty.emptyCanAdd",
                false => "voice.watchParty.emptyCantAdd",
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
                .child(div().max_w(px(320.)).child(text(cx.t(words))))
        }
    };
    let label = cx.t("voice.watchParty.closePanel");
    let front = colour(cx.colours().fg);
    let sign_of = ("close-party", icon::XMARK, front);
    let close = party.is_none().then(|| tool(sign_of, label, None, window, cx).on_click(closes));
    let head = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(16.))
                .line_height(relative(1.2))
                .font_weight(FontWeight::BOLD)
                .child(text(cx.t("voice.watchParty.title"))),
        )
        .children(close);
    let side = div()
        .id("party-side")
        .size_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(head)
        .children(party.as_ref().map(|party| now_watching(party, home, cx)));
    let side = scrolls("party-side", scrolled, Bar::Page, side, window, cx);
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
                it.flex_col().items_center().child(large).child(side.w_full().flex_1().min_h_0())
            }
            false => it.items_start().child(large).child(side.flex_none().w(px(SIDE)).h_full()),
        })
}
