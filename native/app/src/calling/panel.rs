//! Over a chat while there's a call in it: with somebody (`CallPanel.jsx`), the two of us, how it's going, and what can be
//! done, with their screens and cameras; in a group (`GroupCallPanel.jsx`), whoever's in it, and the way in for whoever isn't.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Corners, DismissEvent, Div, Entity, FocusHandle,
    Focusable, FontWeight, KeystrokeEvent, MouseButton, MouseDownEvent, Pixels, Render, Role,
    SharedString, Stateful, Task, Toggled, Window, div, prelude::*, px,
};
use voicaw_call::What;
use voicaw_client::calls::{Call, Stage, With};
use voicaw_client::pages::Route;

use super::controls::{
    HoldToTalk, Shades, Size, button, camera, camera_words, screen, sign, toggles,
};
use super::face::{Face, face};
use super::room::{self, Now};
use super::show::Show;
use super::stage::{Spot, StageView};
use super::stage_bar::live;
use super::volume::VolumeMenu;
use super::{Calling, name_of, route_of, streams};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::frame::Frame;
use crate::full::Leave;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::title_bar;
use crate::ui::{colour, icon, placed, text, tip};
use crate::voice::clock;
use crate::{menu, message_box};

/// How large somebody is.
const PICTURE: f32 = 72.;
const SMALL: f32 = 52.;
/// How wide a camera is at most.
const CAMERA: f32 = 320.;
const GROUP_CAMERA: f32 = 220.;
/// How far down somebody's muted sign is in a group, over their name.
const MUTED: f32 = 32.;

pub struct Panel {
    home: Entity<Home>,
    calling: Entity<Calling>,
    /// The chat it's over.
    of: Route,
    hold_to_talk: Entity<HoldToTalk>,
    /// Of those who can be pressed.
    others: HashMap<i64, Other>,
    /// Somebody's.
    menu: Option<(i64, Entity<VolumeMenu>)>,
    /// Every second, while there's a time to be shown.
    ticks: Option<Task<()>>,
    /// Where cameras are in place of pictures, by whose.
    cameras: HashMap<i64, Entity<Show>>,
    stage: Option<Entity<StageView>>,
    /// A screen that's watched while a camera is large.
    small: Option<(String, Entity<Show>)>,
    /// Whoever a call's with shared their screen when it was last looked at.
    was_live: bool,
}

#[derive(Clone)]
struct Other {
    focus: FocusHandle,
    place: Rc<Cell<Bounds<Pixels>>>,
}

struct Shown {
    id: i64,
    name: SharedString,
    is_muted: bool,
    is_speaking: bool,
    is_live: bool,
    /// Their camera is the large one.
    is_large: bool,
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
        let others = HashMap::new();
        cx.observe_keystrokes(Self::key).detach();
        let id = cx.entity_id();
        cx.on_release(move |this, cx| {
            this.leaves_full(cx);
            this.calling.update(cx, |calling, cx| calling.on_page(id, false, cx));
        })
        .detach();
        let mut this = Self {
            home,
            calling,
            of,
            hold_to_talk,
            others,
            menu: None,
            ticks: None,
            cameras: HashMap::new(),
            stage: None,
            small: None,
            was_live: false,
        };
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

    fn is_connected(now: Option<&Now>) -> bool {
        now.is_some_and(|now| now.stage == room::Stage::Connected)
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
        let is_there = call.as_ref().is_some_and(|call| self.now(call, cx).is_some());
        let inside = call.or_else(|| self.going(cx)).map(|call| self.inside(&call, cx));
        let inside = inside.unwrap_or_default();
        if self.menu.as_ref().is_some_and(|(who, _)| !is_there || !inside.contains(who)) {
            self.close_menu(window, cx);
        }
        self.others.retain(|id, _| inside.contains(id));
        for id in inside {
            self.others.entry(id).or_insert_with(|| {
                let focus = cx.focus_handle().tab_stop(true);
                Other { focus, place: Rc::default() }
            });
        }
        let (id, is_here) = (cx.entity_id(), self.call(cx).is_some());
        self.calling.clone().update(cx, |calling, cx| calling.on_page(id, is_here, cx));
        self.watches(cx);
        self.shows(window, cx);
        cx.notify();
    }

    /// Whoever's there, while we're in it.
    fn there(&self, cx: &App) -> Option<Now> {
        let call = self.call(cx)?;
        self.now(&call, cx).filter(|now| Self::is_connected(Some(now)))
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

    /// What's to be seen of whom.
    fn shows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.there(cx);
        let looking = self.calling.read(cx).looking().clone();
        let is_large = looking.stage().is_some() && now.is_some();
        let is_here = is_large && !self.calling.read(cx).is_in_window();
        if is_here != self.stage.is_some() {
            self.leaves_full(cx);
            self.stage = is_here.then(|| {
                let (home, calling) = (self.home.clone(), self.calling.clone());
                cx.new(|cx| StageView::new(home, calling, Spot::Page, window, cx))
            });
        }
        let small = looking.watching().filter(|_| now.is_some() && looking.focused().is_some());
        if small != self.small.as_ref().map(|(who, _)| who.as_str()) {
            self.small = small.map(|who| (who.to_owned(), self.show(who, What::Screen, cx)));
        }
        let on: Vec<(i64, String)> = now
            .iter()
            .flat_map(Now::cameras)
            .filter(|who| looking.focused() != Some(who))
            .filter_map(|who| Some((who.parse().ok()?, who.to_owned())))
            .collect();
        self.cameras.retain(|id, _| on.iter().any(|(one, _)| one == id));
        for (id, who) in on {
            if !self.cameras.contains_key(&id) {
                let show = self.show(&who, What::Camera, cx);
                self.cameras.insert(id, show);
            }
        }
    }

    fn show(&self, who: &str, what: What, cx: &mut Context<Self>) -> Entity<Show> {
        let calling = self.calling.clone();
        cx.new(|cx| {
            let mut show = Show::new(calling, (who.to_owned(), what), what == What::Camera, cx);
            show.set_corners(Corners::all(px(streams::ROUND)));
            show
        })
    }

    fn leaves_full(&self, cx: &mut App) {
        if let Some(stage) = self.stage.as_ref().filter(|it| it.read(cx).is_full()) {
            stage.update(cx, |_, cx| cx.emit(Leave));
        }
    }

    /// While a camera is large: Escape is everybody again, and left and right are the others'.
    fn key(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let held = key.modifiers;
        let is_typing = event.context_stack.iter().any(|it| it.contains(message_box::TYPING));
        let frame = window.root::<Frame>().flatten();
        // What's open has its own keys, and so has another window.
        let is_covered = frame.is_none_or(|frame| {
            let frame = frame.read(cx);
            frame.has_dialog() || frame.has_menu()
        });
        let is_elsewhere = !window.is_window_active() || is_covered || self.menu.is_some();
        if held.control || held.alt || held.platform || is_typing || is_elsewhere {
            return;
        }
        let Some(now) = self.there(cx) else { return };
        let looking = self.calling.read(cx).looking().clone();
        let Some(focused) = looking.focused() else { return };
        let on: Vec<_> = now.cameras().collect();
        let at = on.iter().position(|id| *id == focused).unwrap_or(0);
        let next = match key.key.as_str() {
            "escape" => None,
            "left" if on.len() > 1 => Some(on[(at + on.len() - 1) % on.len()]),
            "right" if on.len() > 1 => Some(on[(at + 1) % on.len()]),
            _ => return,
        };
        self.calling.update(cx, |calling, cx| calling.focus(next, cx));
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

    fn open_menu(
        &mut self,
        (person, name): (i64, SharedString),
        by: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = cx.new(|cx| VolumeMenu::new(person, name, by, window, cx));
        cx.subscribe_in(&menu, window, |this, menu, _: &DismissEvent, window, cx| {
            if this.menu.as_ref().is_some_and(|(_, open)| open == menu) {
                this.close_menu(window, cx);
            }
        })
        .detach();
        window.focus(&menu.focus_handle(cx), cx);
        self.menu = Some((person, menu));
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((person, menu)) = self.menu.take() else { return };
        if menu.focus_handle(cx).is_focused(window)
            && let Some(them) = self.others.get(&person)
        {
            window.focus(&them.focus, cx);
        }
        cx.notify();
    }

    fn one(&self, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Shown { id, ref name, is_muted, is_speaking, is_live, .. } = *shown;
        let is_group = matches!(self.of, Route::Group(_));
        let home = self.home.clone();
        // Who's talking is known a moment after they're muted.
        let is_speaking = is_speaking && !is_muted;
        let camera = self.cameras.get(&id);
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

    /// In the call, pressing somebody else is how loud they are. Whose camera is on, ours too, is large from then on, or not
    /// any more.
    fn person(
        &self,
        shown: &Shown,
        is_there: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (id, name) = (shown.id, shown.name.clone());
        let one = self.one(shown, window, cx).id(("other", id.unsigned_abs()));
        let is_seen = shown.is_large || self.cameras.contains_key(&id);
        let is_ours = id == self.home.read(cx).directory().me();
        let state = match shown.is_muted {
            _ if shown.is_large => "-large",
            _ if is_seen => "-seen",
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
        let can_press = is_there && (is_seen || !is_ours);
        let Some(Other { focus, place }) = self.others.get(&id).filter(|_| can_press) else {
            return one.when(matches!(self.of, Route::Group(_)), |it| it.tooltip(tip(name)));
        };
        let is_large = shown.is_large;
        let says = match is_seen {
            _ if is_large => cx.t("voice.camera.backToEveryone"),
            true if is_ours => cx.t("voice.camera.focusOwnHint"),
            true => cx.t_with("voice.camera.focusHint", &[("name", &name)]),
            false => cx.t_with("voice.userVolume.dialogLabel", &[("name", &name)]),
        };
        let (whose, by) = (name.clone(), place.clone());
        let at_pointer = cx.listener(move |this, press: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            window.prevent_default();
            this.open_menu((id, whose.clone()), menu::at(press.position), window, cx);
        });
        one.role(Role::Button)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .track_focus(focus)
            .cursor_pointer()
            .when(is_seen, |it| {
                it.aria_toggled(if is_large { Toggled::True } else { Toggled::False })
            })
            .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| {
                // The first of two has made it large by now.
                match click.click_count() {
                    1 if is_seen => this.calling.update(cx, |calling, cx| {
                        let who = id.to_string();
                        calling.focus((!is_large).then_some(who.as_str()), cx);
                    }),
                    1 => this.open_menu((id, name.clone()), by.get(), window, cx),
                    2 if is_seen => {
                        if let Some(stage) = &this.stage {
                            stage.update(cx, |stage, cx| stage.toggle_full(window, cx));
                        }
                    }
                    _ => {}
                }
            }))
            // Nobody sets how loud they are for themselves.
            .when(!is_ours, |it| it.on_mouse_down(MouseButton::Right, at_pointer))
            .child(placed(place))
            .children(ring(focus, 6., 0., window, cx))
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
            Stage::Active if Self::is_connected(there) => {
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
        let focus = own_focus("join-call".into(), window, cx).tab_stop(!is_disabled);
        let colours = cx.colours();
        let (front, under) = (colour(colours.on_accent), colour(colours.success_hover));
        let (label, of) = (cx.t("calls.group.join"), self.of.clone());
        let press = move |_: &ClickEvent, _: &mut Window, _: &mut App| {
            if let Route::Group(id) = &of {
                calls.start_in_group(id);
            }
        };
        div()
            .id("join-call")
            .named("join-call")
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus)
            .relative()
            .py(px(10.))
            .px(px(28.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .gap(px(4.))
            .bg(colour(colours.success))
            .hover(move |it| it.bg(under))
            .text_color(front)
            .text_size(px(15.))
            .line_height(px(23.))
            .font_weight(FontWeight::BOLD)
            .when(!is_disabled, |it| it.cursor_pointer().on_click(press))
            .child(sign(icon::PHONE, 15.).text_color(front))
            .child(text(label))
            .children(ring(&focus, 6., 0., window, cx))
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
        let there = now.as_ref().filter(|_| Self::is_connected(now.as_ref()));
        let me = self.home.read(cx).directory().me();
        let is_group = matches!(call.with, With::Group { .. });
        let looking = self.calling.read(cx).looking().clone();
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
                let is_large = looking.focused() == Some(&known);
                let name = self.name(id, call, cx);
                Shown { id, name, is_muted, is_speaking, is_live, is_large }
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
        let people = people.when(!self.cameras.is_empty(), |it| it.items_center());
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
            .children(there.map(|_| self.troubles(cx)).unwrap_or_default())
            .when(mine && !call.is_offered(), |it| it.child(self.buttons(window, cx)))
            .when(!mine, |it| it.child(self.join(window, cx)))
            .children(self.menu.as_ref().map(|(_, menu)| menu.clone()))
            .into_any_element()
    }

    /// Why our screen isn't shared, and why our camera isn't on.
    fn troubles(&self, cx: &App) -> Vec<Stateful<Div>> {
        let calling = self.calling.read(cx);
        let screen = calling.screen_trouble().map(|_| "voice.errors.screenShareFailed");
        let screen = screen.map(|words| ("screen-trouble", words));
        let camera = calling.camera_trouble().map(|why| ("camera-trouble", camera_words(why)));
        let row = |(id, words): (&'static str, &'static str)| {
            let words = cx.t(words);
            div()
                .id(id)
                .named(id)
                .role(Role::Alert)
                .aria_label(words.clone())
                .px(px(16.))
                .text_center()
                .text_color(colour(cx.colours().warning))
                .child(text(words))
        };
        screen.into_iter().chain(camera).map(row).collect()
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
        let stage = self.stage.as_ref().map(|stage| {
            let is_full = stage.read(cx).is_full();
            let room = window.viewport_size().height - px(title_bar::HEIGHT);
            // As wide as there is, also when it can't be as high as that would make it; and as large while it's elsewhere.
            let place = div().relative().w_full().flex_none().max_h(room * 0.4).overflow_hidden();
            let high = div().w_full().aspect_ratio(16. / 9.);
            let stage = div().absolute().inset_0().child(stage.clone());
            place.child(high).when(!is_full, |it| it.child(stage)).into_any_element()
        });
        let small = self.small.as_ref().map(|(who, show)| {
            let of = (called(who, cx), *who == now.me);
            streams::small(show, of, &self.calling, window, cx).into_any_element()
        });
        let calling = self.calling.read(cx);
        let looking = calling.looking().clone();
        let away = looking.stage().filter(|_| calling.is_in_window()).map(|(what, who)| {
            let of = (what, &called(who, cx), who == now.me);
            streams::away(of, &self.calling, window, cx).into_any_element()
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
