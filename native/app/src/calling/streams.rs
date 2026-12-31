//! What a call's panel has of screens and cameras besides the large one: cameras in place of pictures (`CameraVideo.jsx`), a
//! screen that goes on small under a camera (`StreamTile.jsx`), and the ones that could be watched (`CallStream.jsx`).

use gpui::{
    App, ClickEvent, Context, Div, Entity, FontWeight, Role, SharedString, Stateful, Window, div,
    prelude::*, px, relative,
};
use voicaw_call::What;
use voicaw_client::theme::RADIUS_SM;

use super::Calling;
use super::controls::sign;
use super::face::{Face, face};
use super::show::Show;
use super::stage_bar::live;
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{Moves, TEXT, colour, moving, text, tip, under_pointer};

/// Corners of a camera, and of a screen that's small.
pub const ROUND: f32 = 8.;
/// Somebody's picture where their camera is to be.
const PICTURE: f32 = 72.;
const COMES: Moves =
    Moves { lasts: std::time::Duration::from_millis(150), ease: [0.25, 0.1, 0.25, 1.] };

/// Somebody's camera, `wide` across.
pub fn camera(
    show: &Entity<Show>,
    (who, name): (i64, &str),
    (wide, is_speaking): (f32, bool),
    home: &Entity<Home>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let how = Face { side: PICTURE, ring: 0., is_speaking: false };
    let is_here = show.read(cx).natural().is_some();
    let waits = (!is_here)
        .then(|| home.update(cx, |home, cx| face(who, name, how, home, window, cx)))
        .map(|face| div().absolute().inset_0().flex().items_center().justify_center().child(face));
    let online = colour(cx.colours().online);
    div()
        .relative()
        .flex_none()
        .w(px(wide))
        .h(px(wide * 9. / 16.))
        .overflow_hidden()
        .rounded(px(ROUND))
        .bg(gpui::black())
        .children(waits)
        .child(show.clone())
        .when(is_speaking, |it| {
            let ring = div().absolute().inset_0().rounded(px(ROUND));
            it.child(ring.border_2().border_color(online))
        })
}

/// The screen that's watched while a camera is large: a press brings it back.
pub fn small(
    show: &Entity<Show>,
    (name, is_ours): (SharedString, bool),
    calling: &Entity<Calling>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let label = match is_ours {
        true => cx.t("voice.stream.yourStream"),
        false => cx.t_with("voice.stream.screenOf", &[("name", &name)]),
    };
    let focus = own_focus("small-screen".into(), window, cx).tab_stop(true);
    let over = window.use_keyed_state("small-screen-over", cx, |_, _| false);
    let (back, stops, is_over) = (calling.clone(), calling.clone(), *over.read(cx));
    let stop = own_focus("small-screen-stop".into(), window, cx).tab_stop(true);
    let is_reached = stop.is_focused(window) && window.last_input_was_keyboard();
    let there = if is_over || is_reached { 1. } else { 0. };
    let there = moving("small-screen-stops", there, COMES, window, cx);
    let says = cx.t("voice.stream.stopWatching");
    let behind = || gpui::black().opacity(0.6);
    let stop = div()
        .id("small-screen-stop")
        .named("small-screen-stop")
        .role(Role::Button)
        .aria_label(says.clone())
        .tooltip(tip(says))
        .track_focus(&stop)
        .absolute()
        .top(px(6.))
        .right(px(6.))
        .size(px(28.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .bg(behind())
        .hover(|it| it.bg(gpui::black().opacity(0.8)))
        .opacity(there)
        .cursor_pointer()
        .on_click(move |_: &ClickEvent, _, cx| {
            cx.stop_propagation();
            stops.update(cx, |calling, cx| calling.watch(None, cx));
        })
        .child(under_pointer())
        .child(sign(icon::XMARK, TEXT).text_color(gpui::white()))
        .children(ring(&stop, 4., 0., window, cx));
    let words = || {
        let it = div().px(px(8.)).py(px(2.)).rounded(px(4.));
        it.bg(behind()).text_color(gpui::white())
    };
    let corner = || div().absolute().bottom(px(6.)).flex();
    let called = words().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD);
    let signs = words().text_size(px(12.)).child(live(cx));
    div()
        .id("small-screen")
        .named("small-screen")
        .role(Role::Button)
        .aria_label(label.clone())
        .tooltip(tip(cx.t("voice.stream.bringToStage")))
        .track_focus(&focus)
        .relative()
        .rounded(px(ROUND))
        .bg(gpui::black())
        .cursor_pointer()
        .on_hover(move |is_over, _, cx| {
            over.update(cx, |over, cx| {
                *over = *is_over;
                cx.notify();
            });
        })
        .on_click(move |_: &ClickEvent, _, cx| {
            back.update(cx, |calling, cx| calling.focus(None, cx));
        })
        .child(show.clone())
        .child(corner().left(px(6.)).right(px(56.)).child(called.child(text(label))))
        .child(corner().right(px(6.)).child(signs))
        .child(stop)
        .children(ring(&focus, ROUND, 0., window, cx))
}

/// Instead of something that isn't here.
fn note(cx: &App) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(ROUND))
        .bg(colour(cx.colours().bg_elevated))
}

/// What's large is in its own window: it can be brought back, or be over.
pub fn away(
    (what, name, is_ours): (What, &SharedString, bool),
    in_channel: bool,
    calling: &Entity<Calling>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let is_camera = what == What::Camera;
    let (says, stops) = match is_camera {
        true if is_ours => ("voice.camera.ownPoppedOut", "voice.camera.backToEveryone"),
        true => ("voice.camera.poppedOut", "voice.camera.backToEveryone"),
        false => {
            let says = match (in_channel, is_ours) {
                (true, true) => "guilds.voice.ownStreamPoppedOut",
                (true, false) => "guilds.voice.streamPoppedOut",
                (false, true) => "calls.stream.ownPoppedOut",
                (false, false) => "calls.stream.poppedOut",
            };
            (says, "calls.stream.stopWatching")
        }
    };
    let mut button =
        |id: &'static str, label, press: fn(&mut Calling, bool, &mut Context<Calling>)| {
            let calling = calling.clone();
            small_button(id, cx.t(label), window, cx).on_click(move |_: &ClickEvent, window, cx| {
                calling.update(cx, |calling, cx| {
                    press(calling, is_camera, cx);
                    calling.keep_keyboard(window, cx);
                });
            })
        };
    let back = button("bring-back", "calls.stream.bringBack", |calling, _, cx| {
        calling.set_in_window(false, cx);
    });
    let stop = button("stop-away", stops, |calling, is_camera, cx| match is_camera {
        true => calling.focus(None, cx),
        false => calling.watch(None, cx),
    });
    let says = cx.t_with(says, &[("name", name)]);
    let live = (in_channel && !is_camera).then(|| live(cx));
    let says = div().flex_1().min_w_0().child(text(says));
    note(cx).children(live).child(says).child(back).child(stop)
}

/// Somebody shares their screen, and it isn't watched.
pub fn offered(
    who: &str,
    name: &SharedString,
    calling: &Entity<Calling>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let id = SharedString::from(format!("watch {who}"));
    let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
    let says = cx.t_with("calls.stream.sharing", &[("name", name)]);
    let label = cx.t("calls.stream.watch");
    let colours = cx.colours();
    let under = colour(colours.accent_hover);
    let (calling, who) = (calling.clone(), who.to_owned());
    let watch = div()
        .id(id)
        .named_as(|| format!("watch {name}"))
        .role(Role::Button)
        .aria_label(label.clone())
        .track_focus(&focus)
        .relative()
        .flex_none()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(RADIUS_SM))
        .bg(colour(colours.accent))
        .hover(move |it| it.bg(under))
        .text_color(colour(colours.on_accent))
        .text_size(px(13.))
        .line_height(relative(1.5))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .on_click(move |_: &ClickEvent, _, cx| {
            calling.update(cx, |calling, cx| calling.watch(Some(&who), cx));
        })
        .child(text(label))
        .children(ring(&focus, RADIUS_SM, 0., window, cx));
    note(cx).child(live(cx)).child(div().flex_1().min_w_0().child(text(says))).child(watch)
}

/// In a note about what has a window of its own.
pub fn small_button(
    id: &'static str,
    label: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let (behind, front) = (colour(colours.bg_elevated_hover), colour(colours.fg));
    let (accent, on_accent) = (colour(colours.accent), colour(colours.on_accent));
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    div()
        .id(id)
        .named(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .track_focus(&focus)
        .relative()
        .flex_none()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(4.))
        .bg(behind)
        .text_color(front)
        .hover(move |it| it.bg(accent).text_color(on_accent))
        .text_size(px(13.))
        .line_height(relative(1.5))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(text(label))
        .children(ring(&focus, 4., 0., window, cx))
}
