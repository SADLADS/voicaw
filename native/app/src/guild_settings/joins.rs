//! Where the guild says who joined, and who left if that's wanted. Kept as soon as it's changed.

use gpui::{Context, FocusHandle, Render, SharedString, Window, div, prelude::*, px};
use voicaw_client::guilds::{GuildChange, JoinLog, change_guild};
use voicaw_client::permissions::ChannelType;

use super::{Came, about, ask, heading, next_part};
use crate::choices::{Select, Toggle};
use crate::form_dialog::hint;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;

pub(super) struct Joins {
    guild: i64,
    /// As the server has it.
    kept: JoinLog,
    /// Shown at once, until the server says how it is.
    shown: JoinLog,
    came: Came,
    focuses: [FocusHandle; 2],
}

impl Joins {
    pub fn new(guild: i64, cx: &mut Context<Self>) -> Self {
        if let Some(home) = Home::of(cx) {
            cx.observe(&home, |this: &mut Self, _, cx| {
                let now = this.now(cx);
                if this.kept != now {
                    (this.kept, this.shown) = (now, now);
                }
                cx.notify();
            })
            .detach();
        }
        let focuses = [cx.focus_handle(), cx.focus_handle()];
        let (kept, shown) = (JoinLog::default(), JoinLog::default());
        let mut this = Self { guild, kept, shown, came: Came::default(), focuses };
        this.kept = this.now(cx);
        this.shown = this.kept;
        this
    }

    fn now(&self, cx: &Context<Self>) -> JoinLog {
        about(self.guild, cx).map_or(self.kept, |(_, layout, _)| layout.join_log)
    }

    fn save(&mut self, change: GuildChange, shown: JoinLog, cx: &mut Context<Self>) {
        (self.came, self.shown) = (Came::default(), shown);
        let guild = self.guild;
        let take = |this: &mut Self, done: Result<(), SharedString>, cx: &mut Context<Self>| {
            if done.is_err() {
                this.shown = this.kept;
            }
            this.came = Came(Some(done.map(|()| cx.t("guildAdmin.guildSettings.saved"))));
        };
        ask(async move |server| change_guild(&server, guild, &change).await, take, cx);
        cx.notify();
    }
}

impl Render for Joins {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let channels = about(self.guild, cx).map(|(_, layout, _)| layout.channels);
        let channels = channels.unwrap_or_default().into_iter();
        let channels: Vec<_> = channels.filter(|it| it.kind == ChannelType::Text).collect();
        let names = channels.iter().map(|it| format!("#{}", it.name).into());
        let off = cx.t("guildAdmin.guildSettings.joinLog.off");
        let options = [off].into_iter().chain(names).collect();
        let shown = self.shown;
        let chosen = channels.iter().position(|it| Some(it.id) == shown.channel_id);
        let ids: Vec<_> = channels.iter().map(|it| it.id).collect();
        let this = cx.weak_entity();
        let choose = move |at: usize, _: &mut Window, cx: &mut gpui::App| {
            let channel_id = at.checked_sub(1).map(|at| ids[at]);
            // Fails when the dialog's been closed.
            let _ = this.update(cx, |this, cx| {
                if channel_id != this.shown.channel_id {
                    let shown = JoinLog { channel_id, ..this.shown };
                    this.save(GuildChange::JoinsIn(channel_id), shown, cx);
                }
            });
        };
        let label = cx.t("guildAdmin.guildSettings.joinLog.channel");
        let chosen = chosen.map_or(0, |at| at + 1);
        let select = Select::new("join-channel", label, options, chosen, &self.focuses[0], choose);
        let words = [
            cx.t("guildAdmin.guildSettings.joinLog.leaves"),
            cx.t("guildAdmin.guildSettings.joinLog.leavesHint"),
        ];
        let this = cx.weak_entity();
        let leaves = Toggle::new("says-who-left", shown.leaves, words, &self.focuses[1], {
            move |leaves, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    let shown = JoinLog { leaves, ..this.shown };
                    this.save(GuildChange::SaysWhoLeft(leaves), shown, cx);
                });
            }
        });
        let leaves = leaves.disabled(shown.channel_id.is_none());
        next_part(cx)
            .child(heading(cx.t("guildAdmin.guildSettings.joinLog.title")))
            .child(hint(cx.t("guildAdmin.guildSettings.joinLog.hint"), cx))
            .child(div().named("join-channel").child(select))
            .child(div().named("says-who-left").mt(px(14.)).mb(px(22.)).child(leaves))
            .children(self.came.draw(cx))
    }
}
