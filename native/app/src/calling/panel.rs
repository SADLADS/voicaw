//! Over the chat with somebody while there's a call with them (`CallPanel.jsx`): the two of us, how it's going, and what
//! can be done.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DismissEvent, Div, Entity, FocusHandle,
    Focusable, FontWeight, MouseButton, MouseDownEvent, Pixels, Render, Role, SharedString,
    Stateful, Task, Window, div, prelude::*, px,
};
use voicaw_client::calls::{Call, Somebody, Stage, With};

use super::controls::{HoldToTalk, Shades, Size, button, sign, toggles};
use super::face::{Face, face};
use super::room::{self, Now};
use super::volume::VolumeMenu;
use super::{Calling, name_of};
use crate::assets::icon;
use crate::button::ring;
use crate::clock::now;
use crate::home::Home;
use crate::look::Looks;
use crate::menu;
use crate::named::Named;
use crate::ui::{colour, icon, placed, text, tip};
use crate::voice::clock;

const PICTURE: f32 = 72.;

pub struct Panel {
    home: Entity<Home>,
    calling: Entity<Calling>,
    person: i64,
    hold_to_talk: Entity<HoldToTalk>,
    /// Of the other one: where they are.
    focus: FocusHandle,
    place: Rc<Cell<Bounds<Pixels>>>,
    menu: Option<Entity<VolumeMenu>>,
    /// Every second, while there's a time to be shown.
    ticks: Option<Task<()>>,
}

struct Shown<'a> {
    who: &'a Somebody,
    is_muted: bool,
    is_speaking: bool,
}

impl Panel {
    pub fn new(
        home: Entity<Home>,
        calling: Entity<Calling>,
        person: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe_in(&calling, window, |this, _, window, cx| this.changed(window, cx)).detach();
        let hold_to_talk = cx.new(|cx| HoldToTalk::new(calling.clone(), Size::Round, window, cx));
        let (place, menu) = (Rc::default(), None);
        let focus = cx.focus_handle().tab_stop(true);
        let mut this =
            Self { home, calling, person, hold_to_talk, focus, place, menu, ticks: None };
        this.changed(window, cx);
        this
    }

    /// The one with them.
    fn call(&self, cx: &App) -> Option<Call> {
        let is_theirs =
            |call: &Call| matches!(&call.with, With::Person(who) if who.id == self.person);
        self.calling.read(cx).calls().now().filter(is_theirs)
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
        let since = call.as_ref().and_then(|call| call.answered_at);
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
        let is_there = call.and_then(|call| self.now(&call, cx)).is_some();
        if !is_there {
            self.close_menu(window, cx);
        }
        cx.notify();
    }

    fn open_menu(&mut self, by: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(call) = self.call(cx) else { return };
        let With::Person(who) = &call.with else { return };
        let (person, name) = (who.id, name_of(who, self.home.read(cx)));
        let menu = cx.new(|cx| VolumeMenu::new(person, name, by, window, cx));
        cx.subscribe_in(&menu, window, |this, menu, _: &DismissEvent, window, cx| {
            if this.menu.as_ref() == Some(menu) {
                this.close_menu(window, cx);
            }
        })
        .detach();
        window.focus(&menu.focus_handle(cx), cx);
        self.menu = Some(menu);
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        if menu.focus_handle(cx).is_focused(window) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn one(&self, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Shown { who, is_muted, is_speaking } = *shown;
        let home = self.home.clone();
        // Who's talking is known a moment after they're muted.
        let how = Face { side: PICTURE, ring: 3., is_speaking: is_speaking && !is_muted };
        let face = home.update(cx, |home, cx| face(who.id, &who.name, how, home, window, cx));
        let colours = cx.colours();
        let muted = is_muted.then(|| {
            let says = cx.t("calls.panel.muted");
            div()
                .id(("muted", who.id.unsigned_abs()))
                .role(Role::Image)
                .aria_label(says.clone())
                .tooltip(tip(says))
                .absolute()
                .right(px(-4.))
                .bottom(px(-4.))
                .size(px(26.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colour(colours.bg_elevated))
                .child(sign(icon::MICROPHONE_SLASH, 12.).text_color(colour(colours.danger_text)))
        });
        div().relative().child(face).children(muted)
    }

    /// The other one. In the call, pressing them is how loud they are.
    fn other(
        &self,
        shown: &Shown,
        is_there: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let one = self.one(shown, window, cx).id("other").named(match shown.is_muted {
            true => "other-muted",
            false if shown.is_speaking => "other-talking",
            false => "other",
        });
        if !is_there {
            return one;
        }
        let name = name_of(shown.who, self.home.read(cx));
        let says = cx.t_with("voice.userVolume.dialogLabel", &[("name", &name)]);
        let at_pointer = cx.listener(|this, press: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            window.prevent_default();
            this.open_menu(menu::at(press.position), window, cx);
        });
        one.role(Role::Button)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .track_focus(&self.focus)
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.open_menu(this.place.get(), window, cx);
            }))
            .on_mouse_down(MouseButton::Right, at_pointer)
            .child(placed(&self.place))
            .children(ring(&self.focus, 6., 0., window, cx))
    }

    fn status(&self, call: &Call, now_in: Option<&Now>, cx: &App) -> Div {
        let status: SharedString = match call.stage {
            Stage::Ringing if call.is_ours => cx.t("calls.panel.calling"),
            Stage::Ringing => cx.t("calls.panel.incoming"),
            Stage::Active if Self::is_connected(now_in) => {
                clock((now() - call.answered_at.unwrap_or_else(now)) as f64 / 1000.).into()
            }
            _ if now_in.is_some_and(|now| now.stage == room::Stage::Reconnecting) => {
                cx.t("calls.panel.reconnecting")
            }
            _ => cx.t("calls.panel.connecting"),
        };
        let muted = colour(cx.colours().fg_muted);
        let encrypted = div()
            .id("encrypted")
            .tooltip(tip(cx.t("calls.panel.e2eeHint")))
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
            .named(match call.stage {
                Stage::Active if Self::is_connected(now_in) => "call-lasts",
                Stage::Ringing => "call-rings",
                _ => "call-connects",
            })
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
        let label = cx.t("calls.panel.hangUp");
        let hang_up = button(sign, label, Size::Round, shades, press, window, cx);
        div()
            .flex()
            .gap(px(12.))
            .children(toggles(Size::Round, window, cx))
            .children(self.hold_to_talk.read(cx).is_shown(cx).then(|| self.hold_to_talk.clone()))
            .child(hang_up)
    }

    fn panel(
        &self,
        call: &Call,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let With::Person(them) = &call.with else { return None };
        let now = self.now(call, cx);
        let is_connected = Self::is_connected(now.as_ref());
        let there = now.as_ref().filter(|_| is_connected);
        let speaks = |who: i64| there.is_some_and(|now| now.speaking.contains(&who.to_string()));
        let me = {
            let directory = self.home.read(cx).directory();
            Somebody { id: directory.me(), name: String::new() }
        };
        let theirs = them.id.to_string();
        // Not there yet, they aren't muted either.
        let other = there.and_then(|now| now.others.iter().find(|one| one.id == theirs));
        let ours = Shown {
            who: &me,
            is_muted: cx.settings().muting.is_silent(),
            is_speaking: speaks(me.id),
        };
        let other = Shown {
            who: them,
            is_muted: other.is_some_and(|one| one.is_muted),
            is_speaking: speaks(them.id),
        };
        let ours = self.one(&ours, window, cx);
        let other = self.other(&other, is_connected, window, cx);
        let has_buttons = !call.is_offered();
        let name = name_of(them, self.home.read(cx));
        let colours = cx.colours();
        let panel = div()
            .id("call-panel")
            .named("call-panel")
            .role(Role::Group)
            .aria_label(cx.t_with("calls.panel.label", &[("name", &name)]))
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
            .child(div().flex().gap(px(28.)).child(ours).child(other))
            .child(self.status(call, now.as_ref(), cx))
            .when(has_buttons, |it| it.child(self.buttons(window, cx)))
            .children(self.menu.clone());
        Some(panel.into_any_element())
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let call = self.call(cx);
        let panel = call.and_then(|call| self.panel(&call, window, cx));
        panel.unwrap_or_else(|| div().into_any_element())
    }
}
