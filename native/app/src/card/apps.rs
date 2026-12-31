//! The bots' commands for somebody, on their card (`MemberCard.jsx`): those of the channel that's looked at.

use std::rc::Rc;

use gpui::{Context, Div, Role, div, prelude::*, px};
use voicaw_client::bots::Outcome;
use voicaw_client::chat::Chat;
use voicaw_client::commands::On;
use voicaw_client::pages::Route;
use voicaw_client::permissions::ChannelType;

use super::{Card, Who, label};
use crate::assets::icon;
use crate::bot_form;
use crate::button::{Button, Kind, Size};
use crate::commands::called;
use crate::known::Known;
use crate::look::Looks;
use crate::named::Named;
use crate::pages::Pages;
use crate::talk::around;
use crate::ui::tip;

pub struct Apps {
    channel: Chat,
    known: Rc<dyn Known>,
}

impl Card {
    /// Only in a guild, and where there's a chat.
    pub(super) fn ask_apps(&mut self, cx: &mut Context<Self>) {
        let Who::Person { guild: Some(of), .. } = self.who else { return };
        let route = Pages::of(cx).read(cx).now().cloned();
        let Some(Route::Guild { guild, channel: Some(channel), .. }) = route else { return };
        let home = self.home.read(cx);
        let kind = home.guilds().channel(channel).map(|(_, channel)| channel.kind);
        if guild != of || !matches!(kind, Some(ChannelType::Text | ChannelType::Voice)) {
            return;
        }
        let Some(chat) = home.chats().map(|opened| opened.chats.channel(channel)) else { return };
        let route = Route::guild(guild, Some(channel));
        let Some(known) = around(&self.home, route, Default::default(), cx) else { return };
        self.apps = Some(Apps { channel: chat.clone(), known });
        cx.spawn(async move |this, cx| {
            chat.ask_commands(false).await;
            // Fails when it's closed.
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn run_on(&mut self, command: i64, person: i64, cx: &mut Context<Self>) {
        let Some(apps) = &self.apps else { return };
        let (chat, known, language) = (apps.channel.clone(), apps.known.clone(), cx.language());
        self.member.not_changed = None;
        cx.notify();
        let id = cx.entity_id();
        cx.spawn(async move |this, cx| {
            let done = chat.run_on(command, person, language).await;
            let _ = this.update(cx, |this, cx| match done {
                Ok(Outcome::Form(form)) => cx.defer(move |cx| {
                    cx.with_window(id, |window, cx| bot_form::show(form, known, window, cx));
                }),
                Ok(Outcome::Done) => {}
                Err(why) => {
                    this.member.not_changed = Some(why.into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn apps(&self, person: i64, cx: &mut Context<Self>) -> Option<Div> {
        let apps = self.apps.as_ref()?;
        let all = apps.channel.commands()?;
        let all = all.iter().filter(|one| one.on == On::Person);
        let all = all.map(|one| {
            let command = one.id;
            let press = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                this.run_on(command, person, cx);
            });
            let button = Button::new(("run", command as u64), one.name.clone());
            let button = button.kind(Kind::Secondary).size(Size::Small).icon(icon::ROBOT);
            div()
                .id(("app", command as u64))
                .tooltip(tip(called(&one.bot, &*apps.known)))
                .child(button.on_press(press))
                .named_as(|| format!("app {}", one.name))
        });
        let all: Vec<_> = all.collect();
        if all.is_empty() {
            return None;
        }
        let title = cx.t("commands.apps.label");
        let row = div()
            .id("apps")
            .role(Role::Group)
            .aria_label(title.clone())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .children(all);
        Some(div().mt(px(10.)).child(label(title, cx).mb(px(10.))).child(row))
    }
}
