//! Deleting the guild: only its owner can, once they've typed what it's called.

use gpui::{Context, Entity, Render, Window, div, prelude::*};
use voicaw_client::guilds::delete_guild;

use super::{Came, about, ask};
use crate::button::{Button, Kind, Size};
use crate::form_dialog::hint;
use crate::guild_dialogs::{field, row};
use crate::home::Home;
use crate::look::Looks;
use crate::message_box::MessageBox;

pub(super) struct Deleting {
    guild: i64,
    typed: Entity<MessageBox>,
    came: Came,
}

impl Deleting {
    pub fn new(guild: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let label = cx.t("guildAdmin.guildSettings.deleteConfirmLabel");
        let typed = field(None, label, "", window, cx);
        cx.observe(&typed, |_, _, cx| cx.notify()).detach();
        Self { guild, typed, came: Came::default() }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        self.came = Came::default();
        let guild = self.guild;
        let gone = move |this: &mut Self, done, cx: &mut Context<Self>| match done {
            // The dialog closes with it.
            Ok(()) => {
                if let Some(home) = Home::of(cx) {
                    cx.defer(move |cx| home.update(cx, |home, cx| home.left_guild(guild, cx)));
                }
            }
            Err(why) => this.came = Came(Some(Err(why))),
        };
        ask(async move |server| delete_guild(&server, guild).await, gone, cx);
        cx.notify();
    }
}

impl Render for Deleting {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = self.typed.read(cx).editor().text().to_owned();
        let is_it = about(self.guild, cx).is_some_and(|(guild, ..)| guild.name == typed);
        let delete = Button::new("delete-guild", cx.t("guildAdmin.guildSettings.delete"))
            .kind(Kind::Danger)
            .size(Size::Small)
            .called("delete-guild")
            .disabled(!is_it)
            .on_press(cx.listener(|this, _, _, cx| this.delete(cx)));
        div()
            .child(hint(cx.t("guildAdmin.guildSettings.deleteHint"), cx))
            .child(row(&self.typed, "delete-name", delete, window, cx))
            .children(self.came.draw(cx))
    }
}
