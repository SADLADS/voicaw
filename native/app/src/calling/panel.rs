//! Over a chat while there's a call in it: with somebody (`CallPanel.jsx`), the two of us, how it's going, and what can be
//! done, with their screens and cameras; in a group (`GroupCallPanel.jsx`), whoever's in it, and the way in for whoever isn't.

use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, KeystrokeEvent, Render, Role,
    SharedString, Stateful, Task, Window, div, prelude::*, px,
};
use voicaw_client::calls::{Call, Stage, With};
use voicaw_client::pages::Route;

use super::controls::{
    HoldToTalk, Shades, Size, button, camera, join, screen, sign, toggles, troubles,
};
use super::face::{Face, face};
use super::people::{HasPeople, People, connected};
use super::room::{self, Now};
use super::stage_bar::live;
use super::{Calling, name_of, route_of, streams};
use crate::assets::icon;
use crate::clock::now;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::title_bar;
use crate::ui::{colour, icon, text, tip};
use crate::voice::clock;

/// How large somebody is.
const PICTURE: f32 = 72.;
const SMALL: f32 = 52.;
/// How wide a camera is at most.
const CAMERA: f32 = 320.;
const GROUP_CAMERA: f32 = 220.;
/// And a screen that goes on under a large camera.
const SMALL_SCREEN: f32 = 200.;
/// How far down somebody's muted sign is in a group, over their name.
const MUTED: f32 = 32.;

pub struct Panel {
    home: Entity<Home>,
    calling: Entity<Calling>,
    /// The chat it's over.
    of: Route,
    hold_to_talk: Entity<HoldToTalk>,
    people: People,
    /// Every second, while there's a time to be shown.
    ticks: Option<Task<()>>,
    /// Whoever a call's with shared their screen when it was last looked at.
    was_live: bool,
}

struct Shown {
    id: i64,
    name: SharedString,
    is_muted: bool,
    is_speaking: bool,
    is_live: bool,
}

impl HasPeople for Panel {
    fn people(&mut self) -> &mut People {
        &mut self.people
    }
}

impl Panel {
    pub fn new(
        home: Entity<Home>,
        calling: Entity<Calling>,
        of: Route,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe_in(&calling, window, |this, _, window, cx| this.changed(window, cx)).detach();
        let hold_to_talk = cx.new(|cx| HoldToTalk::new(calling.clone(), Size::Round, window, cx));
        cx.observe_keystrokes(Self::key).detach();
        let people = People::new(home.clone(), calling.clone(), cx);
        let mut this =
            Self { home, calling, of, hold_to_talk, people, ticks: None, was_live: false };
        this.changed(window, cx);
        this
    }

    /// The one here that this device is in, or rung for.
    fn call(&self, cx: &App) -> Option<Call> {
        self.calling.read(cx).calls().now().filter(|call| route_of(&call.with) == self.of)
    }

    /// The one that goes on in this group.
    fn going(&self, cx: &App) -> Option<Call> {
        let Route::Group(id) = &self.of else { return None };
        self.calling.read(cx).calls().in_group(id)
    }

    /// How its sound is, once there's any.
    fn now(&self, call: &Call, cx: &App) -> Option<Now> {
        self.calling.read(cx).now().filter(|now| now.call == call.id)
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let call = self.call(cx);
        // A group's says who's in it instead.
        let is_timed = matches!(self.of, Route::Direct(_));
        let since = call.as_ref().filter(|_| is_timed).and_then(|call| call.answered_at);
        match since {
            None => self.ticks = None,
            Some(since) if self.ticks.is_none() => {
                self.ticks = Some(cx.spawn(async move |this, cx| {
                    loop {
                        let rest = 1000 - (now() - since).rem_euclid(1000);
                        let rest = Duration::from_millis(rest.unsigned_abs());
                        cx.background_executor().timer(rest).await;
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            return;
                        }
                    }
                }));
            }
            Some(_) => {}
        }
        let now = call.as_ref().and_then(|call| self.now(call, cx));
        let is_here = call.is_some();
        let inside = call.or_else(|| self.going(cx)).map(|call| self.inside(&call, cx));
        self.watches(cx);
        let here = (is_here, now.as_ref());
        self.people.follow(inside.unwrap_or_default(), here, window, cx);
        cx.notify();
    }

    /// Whoever's there, while we're in it.
    fn there(&self, cx: &App) -> Option<Now> {
        let call = self.call(cx)?;
        self.now(&call, cx).filter(|now| connected(Some(now)).is_some())
    }

    /// The other one's screen opens by itself, as nobody else watches it. Closed, it stays so until they share again.
    fn watches(&mut self, cx: &mut Context<Self>) {
        let live = self
            .there(cx)
            .filter(|_| matches!(self.of, Route::Direct(_)))
            .and_then(|now| now.others.into_iter().find(|one| one.shares_screen).map(|one| one.id));
        let was_live = std::mem::replace(&mut self.was_live, live.is_some());
        if let Some(who) = live.filter(|_| !was_live) {
            self.calling.clone().update(cx, |calling, cx| {
                if calling.looking().stage().is_none() {
                    calling.watch(Some(&who), cx);
                }
            });
        }
    }

    fn key(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.there(cx);
        self.people.key(event, now.as_ref(), window, cx);
    }

    /// Whom it shows: us first in a call with somebody, and in a group in the order they came.
    fn inside(&self, call: &Call, cx: &App) -> Vec<i64> {
        match &call.with {
            With::Person(who) => vec![self.home.read(cx).directory().me(), who.id],
            // While it only rings here, it's not told who comes and goes.
            With::Group { .. } if call.is_offered() => {
                let going = self.going(cx).filter(|going| going.id == call.id);
                match going.map(|going| going.with) {
                    Some(With::Group { inside, .. }) => inside,
                    _ => vec![call.caller.id],
                }
            }
            With::Group { inside, .. } => inside.clone(),
        }
    }

    fn one(&self, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Shown { id, ref name, is_muted, is_speaking, is_live } = *shown;
        let is_group = matches!(self.of, Route::Group(_));
        let home = self.home.clone();
        // Who's talking is known a moment after they're muted.
        let is_speaking = is_speaking && !is_muted;
        let camera = self.people.cameras.get(&id);
        let face = match camera {
            Some(show) => {
                let most = if is_group { GROUP_CAMERA } else { CAMERA };
                let wide = most.min((f32::from(window.viewport_size().width) - 64.) / 2.);
                streams::camera(show, (id, name), (wide, is_speaking), &home, window, cx)
            }
            None => {
                let side = if is_group { SMALL } else { PICTURE };
                let how = Face { side, ring: 3., is_speaking };
                home.update(cx, |home, cx| face(id, name, how, home, window, cx))
            }
        };
        let colours = cx.colours();
        let muted = is_muted.then(|| {
            let says = cx.t("calls.panel.muted");
            div()
                .id(("muted", id.unsigned_abs()))
                .role(Role::Image)
                .aria_label(says.clone())
                .tooltip(tip(says))
                .absolute()
                .right(px(-4.))
                .map(|it| if is_group { it.top(px(MUTED)) } else { it.bottom(px(-4.)) })
                .size(px(26.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colour(colours.bg_elevated))
                .child(sign(icon::MICROPHONE_SLASH, 12.).text_color(colour(colours.danger_text)))
        });
        let called = is_group.then(|| {
            let called = div().max_w_full().truncate().text_size(px(12.));
            called.text_color(colour(colours.fg_muted)).child(text(name.clone()))
        });
        div()
            .relative()
            .when(is_group, |it| it.flex().flex_col().items_center().gap(px(4.)))
            .when(is_group && camera.is_none(), |it| it.w(px(64.)))
            .child(face)
            .when(is_live, |it| {
                it.child(div().absolute().top(px(-4.)).left(px(-4.)).child(live(cx)))
            })
            .children(muted)
            .children(called)
    }

    fn person(
        &self,
        shown: &Shown,
        is_there: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (id, name) = (shown.id, shown.name.clone());
        let one = self.one(shown, window, cx).id(("other", id.unsigned_abs()));
        let is_ours = id == self.home.read(cx).directory().me();
        let state = match shown.is_muted {
            _ if self.people.is_large(id, cx) => "-large",
            _ if self.people.is_seen(id, cx) => "-seen",
            true => "-muted",
            false if shown.is_speaking => "-talking",
            false => "",
        };
        // In a group there may be many.
        let one = one.named_as(|| match self.of {
            _ if is_ours => format!("ourselves{state}"),
            Route::Group(_) => format!("other{state} {name}"),
            _ => format!("other{state}"),
        });
        if is_there && self.people.can_press(id, cx) {
            return self.people.pressed(one, (id, name), (6., true), window, cx);
        }
        one.when(matches!(self.of, Route::Group(_)), |it| it.tooltip(tip(name)))
    }

    /// How it's going, and what the checks know that by. `mine`: this device is in it, or rung for it.
    fn state(
        &self,
        call: &Call,
        mine: bool,
        there: Option<&Now>,
        cx: &App,
    ) -> (SharedString, &'static str) {
        let is_group = matches!(call.with, With::Group { .. });
        match call.stage {
            _ if !mine => {
                let count = self.inside(call, cx).len() as u64;
                (cx.t_count("calls.group.inCallCount", count, &[]), "call-goes-on")
            }
            Stage::Ringing if !is_group => match call.is_ours {
                true => (cx.t("calls.panel.calling"), "call-rings"),
                false => (cx.t("calls.panel.incoming"), "call-rings"),
            },
            Stage::Active if connected(there).is_some() => {
                let since = call.answered_at.unwrap_or_else(now);
                let lasts = || clock((now() - since) as f64 / 1000.).into();
                (if is_group { cx.t("calls.group.inTheCall") } else { lasts() }, "call-lasts")
            }
            _ if there.is_some_and(|now| now.stage == room::Stage::Reconnecting) => {
                (cx.t("calls.panel.reconnecting"), "call-connects")
            }
            _ => (cx.t("calls.panel.connecting"), "call-connects"),
        }
    }

    fn status(&self, (status, known_as): (SharedString, &'static str), cx: &App) -> Div {
        let hint = match self.of {
            Route::Group(_) => "calls.group.e2eeHint",
            _ => "calls.panel.e2eeHint",
        };
        let muted = colour(cx.colours().fg_muted);
        let encrypted = div()
            .id("encrypted")
            .tooltip(tip(cx.t(hint)))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(12.))
            .font_weight(FontWeight::NORMAL)
            .text_color(muted)
            .child(icon(icon::LOCK).size(px(12.)).text_color(muted))
            .child(text(cx.t("calls.panel.e2ee")));
        let status = div()
            .id("call-status")
            .named(known_as)
            .role(Role::Status)
            .aria_label(status.clone())
            .child(text(status));
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(status)
            .child(encrypted)
    }

    fn buttons(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let shades = Shades {
            front: colour(colours.on_accent),
            behind: Some(colour(colours.danger)),
            front_under: colour(colours.on_accent),
            behind_under: colour(colours.danger_hover),
        };
        let calls = self.calling.read(cx).calls().clone();
        let press = move |_: &ClickEvent, _: &mut Window, _: &mut App| drop(calls.hang_up());
        let sign = ("call-hang-up", icon::PHONE_SLASH);
        let is_group = matches!(self.of, Route::Group(_));
        let label = cx.t(if is_group { "calls.group.leave" } else { "calls.panel.hangUp" });
        let hang_up = button(sign, label, Size::Round, shades, press, window, cx);
        div()
            .flex()
            .gap(px(12.))
            .children(toggles(Size::Round, window, cx))
            .children(self.hold_to_talk.read(cx).is_shown(cx).then(|| self.hold_to_talk.clone()))
            .children(camera(&self.calling, Size::Round, window, cx))
            .children(screen(&self.calling, Size::Round, window, cx))
            .child(hang_up)
    }

    /// Into a group's call, unless there's another one.
    fn join(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let calls = self.calling.read(cx).calls().clone();
        let is_disabled = calls.now().is_some();
        let of = self.of.clone();
        let press = move |_: &ClickEvent, _: &mut Window, _: &mut App| {
            if let Route::Group(id) = &of {
                calls.start_in_group(id);
            }
        };
        let label = cx.t("calls.group.join");
        join("join-call", (label, Some(icon::PHONE)), is_disabled, press, window, cx)
    }

    /// `mine`: this device is in it, or rung for it.
    fn panel(
        &self,
        call: &Call,
        mine: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = self.now(call, cx).filter(|_| mine);
        let there = connected(now.as_ref());
        let me = self.home.read(cx).directory().me();
        let is_group = matches!(call.with, With::Group { .. });
        let shown: Vec<_> = self
            .inside(call, cx)
            .into_iter()
            .map(|id| {
                let known = id.to_string();
                let is_muted = match there {
                    _ if id == me => {
                        (!is_group || there.is_some()) && cx.settings().muting.is_silent()
                    }
                    // Not there yet, they aren't muted either.
                    Some(now) => now.others.iter().any(|one| one.id == known && one.is_muted),
                    None => false,
                };
                let is_speaking = there.is_some_and(|now| now.speaking.contains(&known));
                let is_live = there.is_some_and(|now| now.shares(&known));
                let name = self.name(id, call, cx);
                Shown { id, name, is_muted, is_speaking, is_live }
            })
            .collect();
        let people: Vec<_> = shown
            .iter()
            .map(|one| self.person(one, there.is_some(), window, cx).into_any_element())
            .collect();
        let people = div().flex().map(|it| match is_group {
            true => it.flex_wrap().justify_center().gap(px(16.)).children(people),
            false => it.gap(px(28.)).children(people),
        });
        let people = people.when(!self.people.cameras.is_empty(), |it| it.items_center());
        let streams = there.map(|now| self.streams(now, call, window, cx)).unwrap_or_default();
        let label = match &call.with {
            With::Person(who) => {
                let name = name_of(who, self.home.read(cx));
                cx.t_with("calls.panel.label", &[("name", &name)])
            }
            With::Group { .. } => cx.t("calls.group.label"),
        };
        let status = self.status(self.state(call, mine, now.as_ref(), cx), cx);
        let colours = cx.colours();
        div()
            .id("call-panel")
            .track_focus(&self.calling.read(cx).rest)
            .named("call-panel")
            .role(Role::Group)
            .aria_label(label)
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .pt(px(18.))
            .px(px(16.))
            .pb(px(14.))
            .bg(colour(colours.bg_base))
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .child(people)
            .child(status)
            .children(streams)
            .children(there.map(|_| troubles(&self.calling, cx)).unwrap_or_default())
            .when(mine && !call.is_offered(), |it| it.child(self.buttons(window, cx)))
            .when(!mine, |it| it.child(self.join(window, cx)))
            .children(self.people.menu())
            .into_any_element()
    }

    /// The large one, the small one, and whichever others there are.
    fn streams(
        &self,
        now: &Now,
        call: &Call,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let called = |who: &str, cx: &App| match who.parse() {
            Ok(id) => self.name(id, call, cx),
            Err(_) => cx.t("calls.group.someone"),
        };
        let stage = self.people.stage.as_ref().map(|stage| {
            let is_full = stage.read(cx).is_full();
            let room = window.viewport_size().height - px(title_bar::HEIGHT);
            // As wide as there is, also when it can't be as high as that would make it; and as large while it's elsewhere.
            let place = div().relative().w_full().flex_none().max_h(room * 0.4).overflow_hidden();
            let high = div().w_full().aspect_ratio(16. / 9.);
            let stage = div().absolute().inset_0().child(stage.clone());
            place.child(high).when(!is_full, |it| it.child(stage)).into_any_element()
        });
        let small = self.people.small.as_ref().map(|(who, show)| {
            let of = (called(who, cx), *who == now.me);
            let small = streams::small(show, of, &self.calling, window, cx);
            small.mt(px(8.)).w(px(SMALL_SCREEN)).h(px(SMALL_SCREEN * 9. / 16.)).into_any_element()
        });
        let calling = self.calling.read(cx);
        let looking = calling.looking().clone();
        let away = looking.stage().filter(|_| calling.is_in_window()).map(|(what, who)| {
            let of = (what, &called(who, cx), who == now.me);
            streams::away(of, false, &self.calling, window, cx).into_any_element()
        });
        let watching = looking.watching();
        let others = now
            .others
            .iter()
            .filter(|one| one.shares_screen && Some(one.id.as_str()) != watching)
            .map(|one| {
                let name = called(&one.id, cx);
                streams::offered(&one.id, &name, &self.calling, window, cx).into_any_element()
            });
        let others: Vec<_> = others.collect();
        stage.into_iter().chain(away).chain(small).chain(others).collect()
    }

    fn name(&self, id: i64, call: &Call, cx: &App) -> SharedString {
        let home = self.home.read(cx);
        match &call.with {
            With::Person(who) if who.id == id => name_of(who, home),
            _ => match home.directory().name(id) {
                "" => cx.t("calls.group.someone"),
                name => name.to_owned().into(),
            },
        }
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match (self.call(cx), self.going(cx)) {
            (Some(mine), _) => self.panel(&mine, true, window, cx),
            (None, Some(going)) => self.panel(&going, false, window, cx),
            (None, None) => div().into_any_element(),
        }
    }
}
