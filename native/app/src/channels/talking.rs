//! Whoever's in a voice channel, under it (`guild/VoiceChannelMembers.jsx`).

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{
    App, Bounds, ClickEvent, Context, CursorStyle, Div, Entity, FocusHandle, Focusable,
    MouseButton, MouseDownEvent, Pixels, Role, SharedString, Stateful, Subscription, WeakEntity,
    Window, div, prelude::*, px,
};
use voicaw_client::guilds::{Channel, InVoice};
use voicaw_client::pages::Route;
use voicaw_client::theme::TEXT_MD;

use super::carrying::PICTURE;
use super::{Channels, INSIDE};
use crate::button::{own_focus, ring};
use crate::calling::Calling;
use crate::calling::face::Face;
use crate::calling::in_voice;
use crate::calling::room::Stage;
use crate::calling::volume::VolumeMenu;
use crate::card::{Card, Place};
use crate::home::Home;
use crate::look::Looks;
use crate::menu;
use crate::named::Named;
use crate::ui::{colour, placed, text, tip};

pub(super) struct Talking {
    /// Follows who's talking.
    follows: Option<Subscription>,
    /// How loud somebody is, and who had the keyboard before.
    menu: Option<(Entity<VolumeMenu>, FocusHandle)>,
    /// Where they are.
    places: RefCell<HashMap<i64, Place>>,
    /// Somebody's, while it's open.
    card: WeakEntity<Card>,
}

impl Default for Talking {
    fn default() -> Self {
        let card = WeakEntity::new_invalid();
        Self { follows: None, menu: None, places: RefCell::default(), card }
    }
}

impl Talking {
    fn place(&self, of: i64) -> Place {
        self.places.borrow_mut().entry(of).or_default().clone()
    }

    pub fn menu(&self) -> Option<Entity<VolumeMenu>> {
        self.menu.as_ref().map(|(menu, _)| menu.clone())
    }
}

/// To be in the voice channel that `route` opens.
pub(super) fn join(route: &Route, cx: &mut App) {
    let calling = Home::of(cx).and_then(|home| home.read(cx).calling().cloned());
    if let (Some(calling), Route::Guild { guild, channel: Some(channel), .. }) = (calling, route) {
        calling.read(cx).calls().join_channel(*guild, *channel);
    }
}

/// How somebody's shown.
#[derive(Clone, Copy)]
struct How {
    is_speaking: bool,
    /// We hear them, so how loud they are can be changed.
    is_heard: bool,
}

impl Channels {
    fn calling(&self, cx: &App) -> Option<Entity<Calling>> {
        self.home.read(cx).calling().cloned()
    }

    pub(super) fn follow_calling(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(calling) = self.calling(cx) else { return };
        if self.talking.follows.is_none() {
            self.talking.follows = Some(cx.observe(&calling, |_, _, cx| cx.notify()));
        }
        // Nobody's heard any more.
        if self.talking.menu.is_some() && calling.read(cx).channel().is_none() {
            self.close_volume(window, cx);
        }
    }

    fn open_volume(
        &mut self,
        who: (i64, SharedString),
        by: Bounds<Pixels>,
        from: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closes = |this: &mut Self, menu: &_, window: &mut _, cx: &mut Context<Self>| {
            if this.talking.menu.as_ref().is_some_and(|(open, _)| open == menu) {
                this.close_volume(window, cx);
            }
        };
        self.talking.menu = Some((VolumeMenu::open(who, by, closes, window, cx), from));
        cx.notify();
    }

    fn close_volume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((menu, before)) = self.talking.menu.take() else { return };
        if menu.focus_handle(cx).is_focused(window) {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    pub(super) fn talking(
        &self,
        channel: &Channel,
        may_carry: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let me = self.home.read(cx).directory().me();
        let calling = self.calling(cx);
        let ours = calling.as_ref().map(|calling| calling.read(cx)).filter(|calling| {
            calling.channel().is_some_and(|ours| ours.channel == channel.id)
                && calling.stage().is_some_and(|stage| stage != Stage::Joining)
        });
        let is_ours = ours.is_some();
        let speaking = ours.and_then(Calling::now).map(|now| now.speaking).unwrap_or_default();
        let people = channel.voice.iter().map(|one| {
            let how = How {
                is_speaking: speaking.contains(&one.user_id.to_string()),
                is_heard: is_ours && one.user_id != me,
            };
            let is_carried = self.carrying.is_carried(one.user_id);
            let person = self.person(one, how, window, cx).when(is_carried, |it| it.opacity(0.4));
            if !may_carry || !self.can_be_carried(one, cx) {
                return person;
            }
            let name = self.home.read(cx).directory().name(one.user_id).to_owned();
            let who = (one.user_id, SharedString::from(name), channel.id);
            let take = cx.listener(move |this, press: &MouseDownEvent, _, _| {
                this.take(who.clone(), press);
            });
            person.cursor(CursorStyle::OpenHand).on_mouse_down(MouseButton::Left, take)
        });
        let people: Vec<_> = people.collect();
        let list = div()
            .id("in-voice")
            .role(Role::List)
            .aria_label(cx.t("guilds.voice.inThisChannel"))
            .pl(px(INSIDE))
            .text_size(px(TEXT_MD))
            .text_color(colour(cx.side_colours().fg_muted))
            .children(people);
        let is_over = self.carrying.is_over(channel.id);
        div()
            .relative()
            .when(is_over, |it| it.bg(colour(cx.side_colours().bg_hover)))
            .child(list)
            .child(placed(&self.carrying.list(channel.id)))
    }

    fn person(
        &self,
        one: &InVoice,
        how: How,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let person = one.user_id;
        let name: SharedString = self.home.read(cx).directory().name(person).to_owned().into();
        let looks = Face { side: PICTURE, ring: 2., is_speaking: how.is_speaking };
        let this = cx.weak_entity();
        let opened = move |card: &Entity<Card>, cx: &mut App| {
            let opened = this.update(cx, |this, cx| {
                cx.observe_release(card, |_, _, cx| cx.notify()).detach();
                this.talking.card = card.downgrade();
                cx.notify();
            });
            // The list is gone, and the card stays.
            drop(opened);
        };
        let picture = in_voice::picture((person, &name), looks, &self.home, opened, window, cx);
        let picture = picture.named_as(|| format!("picture in voice {name}"));
        let muted = colour(cx.side_colours().fg_muted);
        let state = if how.is_speaking { "talking" } else { "in voice" };
        let called = name.clone();
        let line = div()
            .id(("person", person.unsigned_abs()))
            .named_as(|| format!("{state} {called}"))
            .aria_label(name.clone())
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(3.))
            .pr(px(8.))
            .child(picture)
            .child(div().flex_1().min_w_0().truncate().child(text(name.clone())))
            .children(in_voice::signs(one, muted, &self.home, cx));
        if !how.is_heard {
            return line.role(Role::ListItem);
        }
        let place = self.talking.place(person);
        let focus = own_focus(("volume of", person.unsigned_abs()).into(), window, cx);
        let focus = focus.tab_stop(true);
        let (whose, by, from) = (name.clone(), place.clone(), focus.clone());
        let press = move |this: &mut Self,
                          click: &ClickEvent,
                          window: &mut Window,
                          cx: &mut Context<Self>| {
            if click.click_count() < 2 {
                this.open_volume((person, whose.clone()), by.get(), from.clone(), window, cx);
            }
        };
        let (whose, from) = (name.clone(), focus.clone());
        let at_pointer = move |this: &mut Self,
                               press: &MouseDownEvent,
                               window: &mut Window,
                               cx: &mut Context<Self>| {
            cx.stop_propagation();
            window.prevent_default();
            let by = menu::at(press.position);
            this.open_volume((person, whose.clone()), by, from.clone(), window, cx);
        };
        let says = tip(cx.t_with("voice.userVolume.dialogLabel", &[("name", &name)]));
        line.role(Role::Button)
            // The pointer's still over it when their card is open.
            .when(self.talking.card.upgrade().is_none(), |it| it.tooltip(says))
            .track_focus(&focus)
            .cursor_pointer()
            .on_click(cx.listener(press))
            .on_mouse_down(MouseButton::Right, cx.listener(at_pointer))
            .child(placed(&place))
            .children(ring(&focus, 4., 0., window, cx))
    }
}
