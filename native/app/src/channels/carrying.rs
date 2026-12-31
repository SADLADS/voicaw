//! Taking somebody from one voice channel to another (`hooks/useVoiceMemberDrag.js`), as whoever runs the guild may.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{
    AnyElement, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    SharedString, deferred, div, point, prelude::*, px,
};
use voicaw_client::guilds::{InVoice, Moving, move_person};
use voicaw_client::permissions::{ChannelType, Permissions};
use voicaw_client::problem::Problem;
use voicaw_client::theme::{RADIUS_MD, TEXT_MD};

use super::Channels;
use super::dragging::{MOVES, Place};
use crate::calling::face::still;
use crate::look::Looks;
use crate::named::Named;
use crate::session::Sessions;
use crate::toast;
use crate::ui::{colour, falls, text};

/// Of somebody's picture in the list.
pub(super) const PICTURE: f32 = 22.;

struct Carried {
    person: i64,
    name: SharedString,
    from: i64,
    pressed_at: Point<Pixels>,
    now: Point<Pixels>,
    /// It's gone far enough.
    is_carried: bool,
    over: Option<i64>,
}

/// Who's carried, and where they can go.
#[derive(Default)]
pub(super) struct Carrying {
    held: Option<Carried>,
    /// Those in each voice channel, all together.
    lists: RefCell<HashMap<i64, Place>>,
}

impl Carrying {
    pub fn list(&self, channel: i64) -> Place {
        self.lists.borrow_mut().entry(channel).or_default().clone()
    }

    fn carried(&self) -> Option<&Carried> {
        self.held.as_ref().filter(|held| held.is_carried)
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn is_on(&self) -> bool {
        self.carried().is_some()
    }

    pub fn is_carried(&self, person: i64) -> bool {
        self.carried().is_some_and(|held| held.person == person)
    }

    /// They'd be moved there now.
    pub fn is_over(&self, channel: i64) -> bool {
        self.carried().is_some_and(|held| held.over == Some(channel) && held.from != channel)
    }
}

impl Channels {
    /// Only the owner and administrators.
    pub(super) fn may_carry(&self, guild: i64, cx: &mut Context<Self>) -> bool {
        let has_calls = Sessions::of(cx).read(cx).config().has_calls;
        let guilds = self.home.read(cx).guilds();
        let layout = guilds.layout(guild);
        has_calls && layout.is_some_and(|it| it.my_permissions.has(Permissions::ADMINISTRATOR))
    }

    /// Bots come by themselves.
    pub(super) fn can_be_carried(&self, one: &InVoice, cx: &Context<Self>) -> bool {
        let directory = self.home.read(cx).directory();
        directory.profile(one.user_id).is_none_or(|profile| !profile.is_bot)
    }

    /// It may be to carry them.
    pub(super) fn take(
        &mut self,
        (person, name, from): (i64, SharedString, i64),
        press: &MouseDownEvent,
    ) {
        self.carrying.held = Some(Carried {
            person,
            name,
            from,
            pressed_at: press.position,
            now: press.position,
            is_carried: false,
            over: None,
        });
    }

    pub(super) fn carry(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(held) = &self.carrying.held else { return };
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.carrying.held = None;
            return cx.notify();
        }
        if !held.is_carried && (event.position - held.pressed_at).magnitude() < MOVES {
            return;
        }
        let scrolled = self.scroll_at_edge(event.position.y);
        // They're still where they were drawn last.
        let over = self.voice_at(event.position - point(px(0.), scrolled), cx);
        let is_in_list = self.scroll.bounds().contains(&event.position);
        if let Some(held) = &mut self.carrying.held {
            (held.now, held.is_carried) = (event.position, true);
            held.over = over.filter(|_| is_in_list);
        }
        cx.notify();
    }

    /// The voice channel there, or whoever's in it.
    fn voice_at(&self, at: Point<Pixels>, cx: &Context<Self>) -> Option<i64> {
        let (_, sections) = self.open(cx)?;
        let is_there = |channel: i64, is_empty: bool| {
            self.dragging.place(Moving::Channel(channel)).get().contains(&at)
                || !is_empty && self.carrying.list(channel).get().contains(&at)
        };
        let sections = sections?;
        let mut rows = sections.iter().flat_map(|section| &section.rows).map(|row| &row.channel);
        rows.find(|it| it.kind == ChannelType::Voice && is_there(it.id, it.voice.is_empty()))
            .map(|it| it.id)
    }

    /// Whether somebody was carried.
    pub(super) fn put_down(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(held) = self.carrying.held.take().filter(|held| held.is_carried) else {
            return false;
        };
        cx.notify();
        let to = held.over.filter(|to| *to != held.from);
        let guild = self.open(cx).map(|(guild, _)| guild.id);
        let server = Sessions::of(cx).read(cx).server().cloned();
        if let (Some(to), Some(guild), Some(server)) = (to, guild, server) {
            cx.spawn(async move |_, cx| {
                // Their own app goes there by itself.
                if let Err(why) = move_person(&server, guild, held.person, to).await {
                    cx.update(|cx| {
                        let problem = Problem::server(&why, cx.language());
                        toast::error(cx.t("guilds.voice.moveFailed"), problem, cx);
                    });
                }
            })
            .detach();
        }
        true
    }

    /// Whoever's carried, at the pointer and over everything.
    pub(super) fn beside_pointer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let held = self.carrying.carried()?;
        let (at, person, name) = (held.now - self.head.get().origin, held.person, &held.name);
        let picture = still(person, name, PICTURE, &self.home, cx);
        let colours = cx.colours();
        let one: Div = div()
            .named("carried")
            .absolute()
            .left(at.x + px(12.))
            .top(at.y + px(8.))
            .max_w(px(220.))
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(4.))
            .pl(px(6.))
            .pr(px(10.))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.popup))
            .shadow(vec![falls(colours.popup_shadow, 4., 12.)])
            .text_size(px(TEXT_MD))
            .text_color(colour(colours.fg))
            .child(picture)
            .child(div().min_w_0().truncate().child(text(name.clone())));
        Some(deferred(one).with_priority(2).into_any_element())
    }
}
