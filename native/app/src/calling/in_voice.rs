//! Somebody in a voice channel, in the list and on its page: their picture, which opens their card, and how they are.

use gpui::{
    App, ClickEvent, Div, Entity, Hsla, Role, SharedString, Stateful, Window, div, prelude::*, px,
};
use voicaw_client::guilds::InVoice;

use super::face::{Face, face};
use super::stage_bar::live;
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::card::{self, Card, Place, Side, Who};
use crate::home::Home;
use crate::look::Looks;
use crate::presence::sign_in_line;
use crate::ui::{placed, tip};

/// `opened`: told of their card.
pub fn picture(
    (person, name): (i64, &SharedString),
    how: Face,
    home: &Entity<Home>,
    opened: impl Fn(&Entity<Card>, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let known = person.unsigned_abs();
    let place = window.use_keyed_state(("place of", known), cx, |_, _| Place::default());
    let place = place.read(cx).clone();
    let focus = own_focus(("picture of", known).into(), window, cx).tab_stop(true);
    let round = how.side / 2.;
    let picture = home.update(cx, |home, cx| face(person, name, how, home, window, cx));
    let at = place.clone();
    div()
        .id(("picture", known))
        .role(Role::Button)
        .aria_label(cx.t_with("app.profile.profileOf", &[("name", name)]))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .rounded_full()
        .cursor_pointer()
        .on_click(move |click: &ClickEvent, window, cx| {
            // Not how loud they are.
            cx.stop_propagation();
            if click.click_count() < 2 {
                let who = Who::Person { id: person, guild: None };
                if let Some(card) = card::open(who, &at, Side::Right, window, cx) {
                    opened(&card, cx);
                }
            }
        })
        .child(picture)
        .child(placed(&place))
        .children(ring(&focus, round, 0., window, cx))
}

/// Nothing if there's nothing to be said of them.
pub fn signs(one: &InVoice, shade: Hsla, home: &Entity<Home>, cx: &App) -> Option<Div> {
    let directory = home.read(cx).directory();
    let is_bot = directory.profile(one.user_id).is_some_and(|profile| profile.is_bot);
    let signs = [
        (one.self_video, icon::VIDEO, "guilds.voice.cameraOn"),
        (is_bot && one.listening, icon::EAR_LISTEN, "guilds.voice.botListening"),
        (one.self_mute || one.self_deaf, icon::MICROPHONE_SLASH, "guilds.voice.muted"),
        (one.self_deaf, icon::HEADPHONES_SLASH_SMALL, "guilds.voice.deafened"),
    ];
    let signs = signs.into_iter().filter(|(is_there, ..)| *is_there);
    let signs = signs.map(|(_, path, says)| {
        let says = cx.t(says);
        div()
            .id(path)
            .role(Role::Image)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .child(sign_in_line(path, 12., shade))
    });
    let signs: Vec<_> = signs.collect();
    (one.self_stream || !signs.is_empty()).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .children(one.self_stream.then(|| live(cx)))
            .children(signs)
    })
}
