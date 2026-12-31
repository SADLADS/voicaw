//! Whoever's in a voice channel, under it (`guild/VoiceChannelMembers.jsx`).

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, MouseButton,
    MouseDownEvent, Pixels, Role, SharedString, Stateful, Subscription, WeakEntity, Window, div,
    prelude::*, px,
};
use voicaw_client::guilds::{Channel, InVoice};
use voicaw_client::pages::Route;
use voicaw_client::theme::TEXT_MD;

use super::{Channels, INSIDE};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::calling::Calling;
use crate::calling::face::{Face, face};
use crate::calling::room::Stage;
use crate::calling::stage_bar::live;
use crate::calling::volume::VolumeMenu;
use crate::card::{self, Card, Place, Side, Who};
use crate::home::Home;
use crate::look::Looks;
use crate::menu;
use crate::named::Named;
use crate::presence::sign_in_line;
use crate::ui::{colour, placed, text, tip};

pub(super) struct Talking {
    /// Follows who's talking.
    follows: Option<Subscription>,
    /// How loud somebody is, and who had the keyboard before.
    menu: Option<(Entity<VolumeMenu>, FocusHandle)>,
    /// Where they are, and their pictures.
    places: RefCell<HashMap<(i64, Part), Place>>,
    /// Somebody's, while it's open.
    card: WeakEntity<Card>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Whole,
    Picture,
}

impl Default for Talking {
    fn default() -> Self {
        let card = WeakEntity::new_invalid();
        Self { follows: None, menu: None, places: RefCell::default(), card }
    }
}

impl Talking {
    fn place(&self, of: i64, part: Part) -> Place {
        self.places.borrow_mut().entry((of, part)).or_default().clone()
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
            self.person(one, how, window, cx)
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
        div().child(list)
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
        let picture = self.picture(person, &name, how, window, cx);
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
            .child(self.signs(one, cx));
        if !how.is_heard {
            return line.role(Role::ListItem);
        }
        let place = self.talking.place(person, Part::Whole);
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

    /// Pressing it opens their card.
    fn picture(
        &self,
        person: i64,
        name: &SharedString,
        how: How,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let place = self.talking.place(person, Part::Picture);
        let focus = own_focus(("picture of", person.unsigned_abs()).into(), window, cx);
        let focus = focus.tab_stop(true);
        let looks = Face { side: 22., ring: 2., is_speaking: how.is_speaking };
        let home = self.home.clone();
        let picture = home.update(cx, |home, cx| face(person, name, looks, home, window, cx));
        let (called, at) = (name.clone(), place.clone());
        div()
            .id(("picture", person.unsigned_abs()))
            .named_as(|| format!("picture in voice {called}"))
            .role(Role::Button)
            .aria_label(cx.t_with("app.profile.profileOf", &[("name", name)]))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .rounded_full()
            .cursor_pointer()
            .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| {
                // Not how loud they are.
                cx.stop_propagation();
                if click.click_count() < 2 {
                    let who = Who::Person { id: person, guild: None };
                    if let Some(card) = card::open(who, &at, Side::Right, window, cx) {
                        cx.observe_release(&card, |_, _, cx| cx.notify()).detach();
                        this.talking.card = card.downgrade();
                        cx.notify();
                    }
                }
            }))
            .child(picture)
            .child(placed(&place))
            .children(ring(&focus, 11., 0., window, cx))
            .into_any_element()
    }

    fn signs(&self, one: &InVoice, cx: &App) -> Div {
        let muted = colour(cx.side_colours().fg_muted);
        let directory = self.home.read(cx).directory();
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
                .child(sign_in_line(path, 12., muted))
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .children(one.self_stream.then(|| live(cx)))
            .children(signs)
    }
}
