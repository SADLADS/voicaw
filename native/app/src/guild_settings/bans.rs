//! Who can't come back, until somebody lets them.

use gpui::{Context, Render, SharedString, Window, div, prelude::*};
use voicaw_client::guilds::{Banned, ask_bans, unban};

use super::{Asked, ask, line, until_there};
use crate::button::{Button, Kind, Size};
use crate::form_dialog::hint;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::text;

pub(super) struct Bans {
    guild: i64,
    all: Asked<Vec<Banned>>,
}

impl Bans {
    pub fn new(guild: i64, cx: &mut Context<Self>) -> Self {
        let take = |this: &mut Self, all, _: &mut Context<Self>| this.all = Some(all);
        ask(async move |server| ask_bans(&server, guild).await, take, cx);
        Self { guild, all: None }
    }

    fn unban(&self, person: i64, cx: &mut Context<Self>) {
        let guild = self.guild;
        let take =
            move |this: &mut Self, done: Result<(), SharedString>, _: &mut Context<Self>| match (
                done,
                &mut this.all,
            ) {
                (Ok(()), Some(Ok(all))) => all.retain(|one| one.id != person),
                (Ok(()), _) => {}
                (Err(why), all) => *all = Some(Err(why)),
            };
        ask(async move |server| unban(&server, guild, person).await, take, cx);
    }
}

impl Render for Bans {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = match until_there(&self.all, cx) {
            Ok(all) => all.clone(),
            Err(instead) => return div().child(instead),
        };
        if all.is_empty() {
            return div().child(hint(cx.t("guildAdmin.guildSettings.noBans"), cx));
        }
        div().children(all.into_iter().map(|Banned { id, username }| {
            let back = Button::new(("unban", id as u64), cx.t("guildAdmin.guildSettings.unban"))
                .kind(Kind::Outline)
                .size(Size::Small)
                .on_press(cx.listener(move |this, _, _, cx| this.unban(id, cx)));
            let name = div().named_as(|| format!("banned {username}")).flex_1().min_w_0();
            let back = div().named_as(|| format!("unban {username}")).flex_none().child(back);
            line().child(name.child(text(username))).child(back)
        }))
    }
}
