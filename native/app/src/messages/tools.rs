//! What can be done with a message: the buttons over it (`.message-menu`), and its menu (`MessageMenu.jsx`).

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, MouseButton, Role, SharedString, Window, div,
    prelude::*, px,
};
use voicaw_client::chat::{Body, Forward, Id, Message, Onward, Poll, is_voice};
use voicaw_client::theme::{DURATION_FAST, RADIUS_MD, RADIUS_SM, TEXT_MD};

use super::row::MessageRow;
use crate::assets::icon;
use crate::known::Known;
use crate::look::Looks;
use crate::menu::{Entry, Item};
use crate::message_text::{Act, Pressed, Target};
use crate::named::Named;
use crate::ui::{colour, ease_out, falls, icon, lifted, tip};

/// Which of it goes for a message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    pub reply: bool,
    pub forward: bool,
    pub edit: bool,
    pub pin: bool,
    pub copy: bool,
    pub versions: bool,
    pub delete: bool,
}

impl Allowed {
    /// `can_write`: not if only what's kept is shown.
    pub fn of(message: &Message, can_write: bool, known: &dyn Known) -> Self {
        let text = message.body.text();
        let copy = text.is_some_and(|text| !text.is_empty());
        let (is_stored, is_notice) = (message.id.stored().is_some(), message.is_notice());
        if !can_write {
            return Self { copy, ..Self::default() };
        }
        let is_mine = known.is_me(&message.by.to_string());
        // Which can be edited in its place.
        let is_written = text.is_some_and(|text| {
            Poll::read(text).is_none() && Forward::read(text).is_none() && !is_voice(text)
        });
        Self {
            reply: is_stored && (!is_notice || matches!(message.body, Body::PollEnded { .. })),
            forward: Onward::of(message).is_some(),
            edit: is_stored && is_mine && is_written,
            pin: is_stored && !is_notice,
            copy,
            versions: has_versions(message),
            delete: is_mine && !is_notice && !matches!(message.id, Id::Sending(_)),
        }
    }

    /// Beside it. One that couldn't be sent can only go.
    fn beside(self) -> bool {
        self.reply || self.delete
    }

    /// What's in its menu. `does`: what's done when one is picked.
    pub fn menu(
        self,
        is_pinned: bool,
        cx: &App,
        does: impl Fn(Act, &mut App) + Clone + 'static,
    ) -> Vec<Entry> {
        let one = |name, path, act: Act| {
            let does = does.clone();
            Item::new(cx.t(name)).icon(path).on_pick(move |_, cx| does(act.clone(), cx))
        };
        let pin = if is_pinned { "chat.messageMenu.unpin" } else { "chat.messageMenu.pin" };
        let mut all: Vec<Entry> = [
            (self.reply, one("common.reply", icon::REPLY, Act::Reply)),
            (self.forward, one("chat.messageMenu.forward", icon::SHARE, Act::Forward)),
            (self.edit, one("chat.messageMenu.edit", icon::PEN_TO_SQUARE, Act::Edit)),
            (self.pin, one(pin, icon::THUMBTACK, Act::Pin)),
            (self.copy, one("chat.messageMenu.copyText", icon::COPY, Act::Copy)),
            (
                self.versions,
                one("chat.messageMenu.editHistory", icon::CLOCK_ROTATE_LEFT, Act::Versions),
            ),
        ]
        .into_iter()
        .filter_map(|(is_there, item)| is_there.then_some(item.into()))
        .collect();
        // One that never got there is done with below it.
        if self.delete && self.pin {
            let does = does.clone();
            let delete = Item::new(cx.t("chat.messageMenu.delete")).icon(icon::TRASH).danger();
            let delete = delete.on_pick_waiting(move |held, _, cx| {
                does(Act::Delete { asks: !held.shift }, cx);
                gpui::Task::ready(Ok(()))
            });
            all.extend([Entry::Line, delete.into()]);
        }
        all
    }
}

/// What a poll said before is mostly that it hadn't ended.
pub fn has_versions(message: &Message) -> bool {
    let is_poll = message.body.text().is_some_and(|text| Poll::read(text).is_some());
    message.is_edited && message.id.stored().is_some() && !is_poll
}

impl MessageRow {
    /// Just over it, so that they never cover what it says; or in its corner if the list's edge would cut them off.
    pub(super) fn tools(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let can = self.allowed();
        if !self.has_tools() || !can.beside() {
            return None;
        }
        let colours = cx.colours();
        let is_pinned = self.message().pin.is_some();
        let pin = if is_pinned { "common.unpin" } else { "common.pin" };
        let buttons = [
            (can.pin, "pin", pin, icon::THUMBTACK, Act::Pin),
            (can.edit, "edit", "common.edit", icon::PEN_TO_SQUARE, Act::Edit),
            (can.reply, "reply", "common.reply", icon::REPLY, Act::Reply),
            (can.forward, "send-on", "chat.messageMenu.forward", icon::SHARE, Act::Forward),
            (can.delete, "delete", "common.delete", icon::TRASH, Act::Delete { asks: true }),
        ];
        let buttons = buttons.into_iter().filter(|(is_there, ..)| *is_there);
        let buttons: Vec<_> = buttons
            .map(|(_, name, words, path, act)| {
                let is_on = is_pinned && act == Act::Pin;
                self.tool(name, cx.t(words), path, is_on, act, cx)
            })
            .collect();
        let near = [(1., 2.), (2., 8.)].map(|(down, blur)| falls(colours.shadow, down, blur));
        let appears = Animation::new(Duration::from_secs_f32(DURATION_FAST / 1000.));
        Some(
            div()
                .absolute()
                .right(px(10.))
                // Its lower edge is the message's upper one.
                .top(px(if self.are_tools_inside() { -7.5 } else { -36. }))
                .child(
                    div()
                        .id("tools")
                        .named("tools")
                        .occlude()
                        .on_hover(cx.listener(|this, is_over, _, cx| this.over_tools(*is_over, cx)))
                        .flex()
                        .gap(px(2.))
                        .p(px(3.))
                        .border_1()
                        .border_color(colour(colours.border_dark))
                        .rounded(px(RADIUS_MD))
                        .bg(colour(colours.bg_elevated))
                        .shadow(near.into())
                        .hover(|it| it.shadow(lifted(colours)))
                        .children(buttons)
                        .with_animation("appears", appears.with_easing(ease_out), |it, at| {
                            it.opacity(at)
                        }),
                ),
        )
    }

    fn tool(
        &self,
        name: &'static str,
        words: SharedString,
        path: &'static str,
        is_on: bool,
        act: Act,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let (shade, over) = match act {
            Act::Delete { .. } => (colours.danger_text, colours.danger_text),
            // It stays lit while it's on.
            _ if is_on => (colours.action_text, colours.action_text),
            _ => (colours.fg_muted, colours.fg),
        };
        let (shade, over) = (colour(shade), colour(over));
        div()
            .id(name)
            .group(name)
            .role(Role::Button)
            .aria_label(words.clone())
            .tooltip(tip(words))
            .flex()
            .items_center()
            .justify_center()
            // The icon's room is a little wider than high.
            .w(px((TEXT_MD * 1.25 + 12.).ceil()))
            .h(px(28.))
            .rounded(px(RADIUS_SM))
            .hover(|it| it.bg(colour(colours.bg_elevated_hover)))
            .cursor_pointer()
            // Whoever types goes on.
            .on_mouse_down(MouseButton::Left, |_, window: &mut Window, _| window.prevent_default())
            .on_click(cx.listener(move |_, event: &gpui::ClickEvent, _, cx| {
                let act = match &act {
                    Act::Delete { .. } => Act::Delete { asks: !event.modifiers().shift },
                    act => act.clone(),
                };
                cx.emit(Pressed(Target::Do(act)));
            }))
            .child(
                icon(path)
                    .size(px(TEXT_MD))
                    .text_color(shade)
                    .group_hover(name, move |it| it.text_color(over)),
            )
            .named(name)
    }
}
