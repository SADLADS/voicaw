//! Somebody's picture, with a ring round it while they talk (`UserAvatar.jsx`).

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, BoxShadow, Div, ElementId, Entity, Hsla, Window, div, point,
    prelude::*, px,
};
use voicaw_client::theme::Theme;

use crate::avatar::avatar;
use crate::home::Home;
use crate::look::Looks;
use crate::session::Sessions;
use crate::ui::{Moves, colour, ease, moving};

const COMES: Moves = Moves { lasts: Duration::from_millis(100), ease: [0.25, 0.1, 0.25, 1.] };
/// At Halloween it breathes.
const BREATHES: Duration = Duration::from_millis(1800);

pub struct Face {
    pub side: f32,
    /// How wide the ring is.
    pub ring: f32,
    pub is_speaking: bool,
}

/// `called`: their name if there's nobody like that here.
pub fn face(
    person: i64,
    called: &str,
    how: Face,
    home: &Home,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let Face { side, ring, is_speaking } = how;
    let face = drawn(person, called, side, home, cx);
    let to = if is_speaking { 1. } else { 0. };
    let id = ElementId::NamedInteger("talks".into(), person.unsigned_abs());
    let there = moving(id, to, COMES, window, cx);
    let online = colour(cx.colours().online);
    let glows = cx.theme() == Theme::Halloween && is_speaking && !cx.reduce_motion();
    let line = |shadow: Vec<BoxShadow>| {
        let away = px(-ring);
        div()
            .absolute()
            .top(away)
            .bottom(away)
            .left(away)
            .right(away)
            .rounded_full()
            .border(px(ring))
            .border_color(online.opacity(there))
            .shadow(shadow)
    };
    let line = (there > 0.).then(|| match glows {
        false => line(Vec::new()).into_any_element(),
        true => line(Vec::new())
            .with_animation("breathes", Animation::new(BREATHES).repeat(), move |it, at| {
                it.shadow(vec![glow(online, at)])
            })
            .into_any_element(),
    });
    div().relative().flex_none().size(px(side)).children(line).child(face)
}

/// Without anything round it.
pub fn still(person: i64, called: &str, side: f32, home: &Entity<Home>, cx: &mut App) -> Div {
    let face = home.update(cx, |home, cx| drawn(person, called, side, home, cx));
    div().flex_none().size(px(side)).child(face)
}

fn drawn(
    person: i64,
    called: &str,
    side: f32,
    home: &Home,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let store = Sessions::of(cx).read(cx).config().s3_endpoint.clone();
    let picture = home.picture(person, px(side), &store);
    let username = home.directory().profile(person).map(|it| it.username.clone());
    avatar(person, username.unwrap_or_else(|| called.to_owned()), picture, px(side))
}

/// `at`: from one breath to the next.
fn glow(online: Hsla, at: f32) -> BoxShadow {
    let half = if at < 0.5 { at * 2. } else { 2. - at * 2. };
    let deep = ease([0.42, 0., 0.58, 1.], half);
    let between = |from: f32, to: f32| from + (to - from) * deep;
    BoxShadow {
        color: online.opacity(between(0.4, 0.55)),
        offset: point(px(0.), px(0.)),
        // Half a style sheet's (`falls`).
        blur_radius: px(between(2., 7.)),
        spread_radius: px(between(0., 4.)),
        inset: false,
    }
}
