//! What can be done with a message: the buttons over it (`.message-menu`), and its menu (`MessageMenu.jsx`).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Bounds, Context, MouseButton, Pixels, Point, Role, SharedString,
    Window, div, prelude::*, px,
};
use voicaw_client::chat::{Body, Forward, Id, Message, Onward, Poll, Reaction, is_voice, reacted};
use voicaw_client::emoji::Quick;
use voicaw_client::theme::{DURATION_FAST, RADIUS_MD, RADIUS_SM, TEXT_MD};

use super::reactions::{kept_picture, picture};
use super::row::MessageRow;
use crate::assets::icon;
use crate::clock::now;
use crate::known::{Known, quick};
use crate::look::Looks;
use crate::menu::{Entry, Item};
use crate::message_text::{Act, Pressed, Target};
use crate::named::Named;
use crate::ui::{colour, ease_out, falls, icon, lifted, placed, tip};

/// How many they react with most are beside a message, and in its menu.
const BESIDE: usize = 3;
const IN_MENU: usize = 6;

/// Which of it goes for a message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    pub react: bool,
    /// To take back what they reacted with.
    pub take_back: bool,
    /// To see who did.
    pub reactions: bool,
    pub reply: bool,
    pub forward: bool,
    pub edit: bool,
    pub pin: bool,
    /// To start a thread from it.
    pub thread: bool,
    pub copy: bool,
    pub versions: bool,
    /// To take away what's under it for its links, for everybody.
    pub remove_previews: bool,
    pub delete: bool,
    /// Whoever runs the server is told.
    pub report: bool,
}

impl Allowed {
    /// `can_write`: not if only what's kept is shown.
    pub fn of(message: &Message, can_write: bool, known: &dyn Known) -> Self {
        // Only this app has it: it can only go.
        if matches!(message.id, Id::Private(_)) {
            return Self::default();
        }
        let text = message.body.text();
        let copy = text.is_some_and(|text| !text.is_empty());
        let (is_stored, is_notice) = (message.id.stored().is_some(), message.is_notice());
        let reactions = is_stored && !reacted(&message.reactions).is_empty();
        if !can_write {
            return Self { copy, reactions, ..Self::default() };
        }
        let may = known.may();
        let is_webhook = message.plain.as_ref().is_some_and(|plain| plain.webhook.is_some());
        let is_mine = !is_webhook && known.is_me(&message.by.to_string());
        // A poll only until it closes.
        let is_written = text.is_some_and(|text| {
            let is_open = |poll: Poll| !poll.is_over(Some(message.at), now() / 1000);
            Poll::read(text).is_none_or(is_open) && Forward::read(text).is_none() && !is_voice(text)
        });
        // A bot is only sent text.
        let is_whole = is_stored && !known.is_text_only();
        Self {
            reply: is_whole && (!is_notice || matches!(message.body, Body::PollEnded { .. })),
            react: is_whole && may.react,
            take_back: is_whole,
            reactions,
            forward: Onward::of(message).is_some(),
            edit: is_stored && is_mine && is_written,
            pin: is_whole && !is_notice && may.pin,
            thread: is_whole
                && !is_notice
                && may.thread
                && message.plain.as_ref().is_some_and(|plain| plain.thread.is_none()),
            copy,
            versions: is_whole && has_versions(message),
            remove_previews: is_whole
                && (is_mine || may.moderate)
                && message.has_previews(&known.place()),
            delete: (is_mine || may.moderate && is_stored)
                && !is_notice
                && !matches!(message.id, Id::Sending(_)),
            report: is_whole && !is_mine && !is_notice,
        }
    }

    /// In a chat that nothing can be written in.
    pub fn without_reply(self, is_closed: bool) -> Self {
        Self { reply: self.reply && !is_closed, ..self }
    }

    /// Beside it. One that couldn't be sent can only go.
    fn beside(self) -> bool {
        self.react || self.forward || self.delete
    }

    /// What's in its menu, which is `at` there. `apps`: the bots' commands for it. `does`: what's done when one is picked.
    pub fn menu(
        self,
        message: &Message,
        known: &dyn Known,
        at: Point<Pixels>,
        apps: Vec<Entry>,
        cx: &App,
        does: impl Fn(Act, &mut App) + Clone + 'static,
    ) -> Vec<Entry> {
        let one = |name, path, act: Act| {
            let does = does.clone();
            Item::new(cx.t(name)).icon(path).on_pick(move |_, cx| does(act.clone(), cx))
        };
        let is_pinned = message.pin.is_some();
        let pin = if is_pinned { "chat.messageMenu.unpin" } else { "chat.messageMenu.pin" };
        // Beside where the menu is.
        let add = {
            let does = does.clone();
            let item = Item::new(cx.t("chat.messageMenu.addReaction")).icon(icon::FACE_SMILE);
            item.on_pick(move |_, cx| does(Act::AddReaction(crate::menu::at(at)), cx))
        };
        let mut all: Vec<Entry> = [
            (self.react, add),
            (
                self.reactions,
                one("chat.messageMenu.viewReactions", icon::USER_GROUP, Act::Reactions(None)),
            ),
            (self.reply, one("common.reply", icon::REPLY, Act::Reply)),
            (self.forward, one("chat.messageMenu.forward", icon::SHARE, Act::Forward)),
            (self.edit, one("chat.messageMenu.edit", icon::PEN_TO_SQUARE, Act::Edit)),
            (self.pin, one(pin, icon::THUMBTACK, Act::Pin)),
            (self.thread, one("chat.messageMenu.createThread", icon::COMMENTS, Act::Thread)),
            (self.copy, one("chat.messageMenu.copyText", icon::COPY, Act::Copy)),
            (
                self.versions,
                one("chat.messageMenu.editHistory", icon::CLOCK_ROTATE_LEFT, Act::Versions),
            ),
            (
                self.remove_previews,
                one(
                    "chat.messageMenu.removePreviews",
                    icon::LINK_SLASH,
                    Act::RemovePreviews { asks: false },
                ),
            ),
        ]
        .into_iter()
        .filter_map(|(is_there, item)| is_there.then_some(item.into()))
        .collect();
        if !apps.is_empty() {
            let item = Item::new(cx.t("commands.apps.label")).icon(icon::ROBOT);
            all.push(item.submenu(apps).into());
        }
        if self.react {
            let quick = quick(known, IN_MENU).into_iter().map(|one| {
                let (does, text) = (does.clone(), Arc::<str>::from(&*one.text));
                let label = cx.t_with("chat.messageMenu.reactWith", &[("name", &one.name)]);
                let is_mine = has_mine(message, &one.text, known);
                let side = px(22.);
                let shown = kept_picture(&one.text, side, &|id| known.emoji(id, side));
                let item = Item::new(label).picture(
                    move || shown().into_any_element(),
                    format!(":{}:", one.code),
                    is_mine,
                );
                item.on_pick(move |_, cx| does(Act::React(text.clone()), cx)).into()
            });
            all.splice(0..0, quick);
        }
        // One that never got there is done with below it.
        let can_delete = self.delete && message.id.stored().is_some();
        if self.report || can_delete {
            all.push(Entry::Line);
        }
        if self.report {
            let report = one("chat.report.menuMessage", icon::FLAG, Act::Report).danger();
            all.push(report.into());
        }
        if can_delete {
            let does = does.clone();
            let delete = Item::new(cx.t("chat.messageMenu.delete")).icon(icon::TRASH).danger();
            let delete = delete.on_pick_waiting(move |held, _, cx| {
                does(Act::Delete { asks: !held.shift }, cx);
                gpui::Task::ready(Ok(()))
            });
            all.push(delete.into());
        }
        all
    }
}

/// They reacted with it.
fn has_mine(message: &Message, reaction: &str, known: &dyn Known) -> bool {
    let is_it = |one: &Reaction| &*one.emoji == reaction && known.is_me(&one.by.to_string());
    message.reactions.iter().any(is_it)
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
        let add = Act::AddReaction(Bounds::default());
        let buttons = [
            (can.react, "add-reaction", "chat.reactions.add", icon::FACE_SMILE, add),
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
        let quick = if can.react { quick(self.known(), BESIDE) } else { Vec::new() };
        let quick: Vec<_> =
            quick.into_iter().enumerate().map(|(at, one)| self.quick(at, one, cx)).collect();
        let line = || div().w(px(1.)).my(px(3.)).bg(colour(colours.border_dark)).into_any_element();
        let line = (!quick.is_empty()).then(line);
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
                        .children(quick)
                        .children(line)
                        .children(buttons)
                        .with_animation("appears", appears.with_easing(ease_out), |it, at| {
                            it.opacity(at)
                        }),
                ),
        )
    }

    /// One that they react with often.
    fn quick(&self, at: usize, one: Quick, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let is_mine = has_mine(self.message(), &one.text, self.known());
        let label = cx.t_with("chat.messageMenu.reactWith", &[("name", &one.name)]);
        let text: Arc<str> = one.text.into();
        let shown = picture(&text, px(18.), self.known());
        div()
            .id(("quick", at))
            .role(Role::Button)
            .aria_label(label)
            .tooltip(tip(format!(":{}:", one.code)))
            .flex()
            .items_center()
            .justify_center()
            .size(px(30.))
            .h(px(28.))
            .rounded(px(RADIUS_SM))
            .when(is_mine, |it| it.bg(colour(colours.accent_soft)))
            .when(!is_mine, |it| it.hover(|it| it.bg(colour(colours.bg_elevated_hover))))
            .cursor_pointer()
            // Whoever types goes on.
            .on_mouse_down(MouseButton::Left, |_, window: &mut Window, _| window.prevent_default())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(Pressed(Target::Do(Act::React(text.clone()))));
            }))
            .child(shown)
            .named("quick")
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
        let place = Rc::new(Cell::new(Bounds::default()));
        let at = placed(&place);
        div()
            .id(name)
            .group(name)
            .role(Role::Button)
            .aria_label(words.clone())
            .relative()
            .child(at)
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
                    Act::AddReaction(_) => Act::AddReaction(place.get()),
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
