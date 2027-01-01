//! The guild's own link, and the others that still work.

use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use voicaw_client::dates::Moment;
use voicaw_client::guilds::{ActiveInvite, ask_invites, revoke_invite};

use super::vanity::OwnLink;
use super::{Asked, ask, heading, line, next_part, until_there};
use crate::assets::code_font;
use crate::button::{Button, Kind, Size};
use crate::form_dialog::{hint, small};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::text;

pub(super) struct Invites {
    own: Entity<OwnLink>,
    all: Asked<Vec<ActiveInvite>>,
}

impl Invites {
    pub fn new(guild: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let take = |this: &mut Self, all, _: &mut Context<Self>| this.all = Some(all);
        ask(async move |server| ask_invites(&server, guild).await, take, cx);
        Self { own: cx.new(|cx| OwnLink::new(guild, window, cx)), all: None }
    }

    fn revoke(code: String, cx: &mut Context<Self>) {
        let gone = code.clone();
        let take =
            move |this: &mut Self, done: Result<(), SharedString>, _: &mut Context<Self>| match (
                done,
                &mut this.all,
            ) {
                (Ok(()), Some(Ok(all))) => all.retain(|one| one.code != gone),
                (Ok(()), _) => {}
                (Err(why), all) => *all = Some(Err(why)),
            };
        ask(async move |server| revoke_invite(&server, &code).await, take, cx);
    }

    /// Whose it is, how often it was used, and until when it can be.
    fn about(invite: &ActiveInvite, cx: &App) -> SharedString {
        let name = ("name", &invite.creator_username as &dyn std::fmt::Display);
        let used = match invite.max_uses.filter(|most| *most > 0) {
            Some(most) => {
                let values = [name, ("uses", &invite.uses)];
                cx.t_count("guildAdmin.guildSettings.inviteUsageLimited", most, &values)
            }
            None => cx.t_count("guildAdmin.guildSettings.inviteUsage", invite.uses, &[name]),
        };
        let Some(at) = invite.expires_at else { return used };
        let date = cx.dates().date_and_time(Moment::here(at * 1000));
        let until = cx.t_with("guildAdmin.guildSettings.inviteExpires", &[("date", &date)]);
        format!("{used} · {until}").into()
    }

    fn list(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let all = match until_there(&self.all, cx) {
            Ok(all) => all.clone(),
            Err(instead) => return instead,
        };
        if all.is_empty() {
            return hint(cx.t("guildAdmin.guildSettings.noInvites"), cx);
        }
        let lines = all.into_iter().map(|invite| {
            let about = Self::about(&invite, cx);
            let code = SharedString::from(invite.code);
            let gone = code.to_string();
            let revoke = Button::new(code.clone(), cx.t("guildAdmin.guildSettings.revoke"))
                .kind(Kind::DangerLine)
                .size(Size::Small)
                .on_press(cx.listener(move |_, _, _, cx| Self::revoke(gone.clone(), cx)));
            let revoke = div().named_as(|| format!("revoke {code}")).flex_none().child(revoke);
            let shown = div().named_as(|| format!("invite {code}")).font_family(code_font(cx));
            line()
                .child(shown.child(text(code)))
                .child(small(about, cx).my(px(4.)).flex_1().min_w_0())
                .child(revoke)
        });
        div().children(lines).into_any_element()
    }
}

impl Render for Invites {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self.list(cx);
        let others = next_part(cx)
            .child(heading(cx.t("guildAdmin.guildSettings.activeInvites")))
            .child(list);
        div().child(self.own.clone()).child(others)
    }
}
