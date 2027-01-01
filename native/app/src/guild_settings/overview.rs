//! What the guild's called and its picture, and where it says who joined.

use gpui::{
    Context, Entity, FontWeight, Render, Role, SharedString, Stateful, Window, div, prelude::*, px,
    rgba,
};
use voicaw_client::attachment::NotSent;
use voicaw_client::guilds::{
    Guild, GuildChange, GuildIcon, LONGEST_GUILD_NAME, change_guild, set_guild_icon,
};

use super::joins::Joins;
use super::{Came, about, ask, icon};
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::cropper::{Cut, pick_picture};
use crate::guild_dialogs::{field, label, row};
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::session::Sessions;
use crate::ui::{colour, text, tip};

const SIDE: f32 = 80.;

pub(super) struct Overview {
    guild: i64,
    name: Entity<MessageBox>,
    joins: Entity<Joins>,
    came: Came,
}

impl Overview {
    pub fn new(guild: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let called = about(guild, cx).map(|(guild, ..)| guild.name).unwrap_or_default();
        let label = cx.t("guildAdmin.addGuild.namePlaceholder");
        let name = field(Some(LONGEST_GUILD_NAME), label, "", window, cx);
        name.update(cx, |name, cx| name.edit(window, cx, |editor| editor.type_text(&called)));
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&name, |this, _, event, cx| {
            if matches!(event, BoxEvent::Submitted) {
                this.rename(cx);
            }
        })
        .detach();
        Self { guild, name, joins: cx.new(|cx| Joins::new(guild, cx)), came: Came::default() }
    }

    /// What's typed, if it's another name.
    fn typed(&self, cx: &Context<Self>) -> Option<String> {
        let typed = self.name.read(cx).editor().text().trim().to_owned();
        let now = about(self.guild, cx)?.0.name;
        (!typed.is_empty() && typed != now).then_some(typed)
    }

    fn rename(&mut self, cx: &mut Context<Self>) {
        if let Some(name) = self.typed(cx) {
            self.change(GuildChange::Name(name), "guildAdmin.guildSettings.saved", cx);
        }
    }

    fn change(&mut self, change: GuildChange, done: &'static str, cx: &mut Context<Self>) {
        self.came = Came::default();
        let guild = self.guild;
        let take =
            move |this: &mut Self, said: Result<(), SharedString>, cx: &mut Context<Self>| {
                this.came = Came(Some(said.map(|()| cx.t(done))));
            };
        ask(async move |server| change_guild(&server, guild, &change).await, take, cx);
        cx.notify();
    }

    fn pick(window: &Window, cx: &mut Context<Self>) {
        let (saying, cutting) = (cx.weak_entity(), cx.weak_entity());
        pick_picture(
            ["guildAdmin.guildSettings.iconNotImage", "guildAdmin.guildSettings.iconTooBig"],
            move |why, cx| {
                // Fails when the dialog's been closed.
                let _ = saying.update(cx, |this, cx| {
                    this.came = Came(why.map(Err));
                    cx.notify();
                });
            },
            move |cut, cx| {
                let _ = cutting.update(cx, |this, cx| this.send(cut, cx));
            },
            window,
            cx,
        );
    }

    fn send(&mut self, cut: &Cut, cx: &mut Context<Self>) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        let icon = match &cut.gif {
            Some((file, part)) => GuildIcon::Moving(file.to_vec(), *part),
            None => GuildIcon::Cut(cut.file.clone()),
        };
        self.came = Came::default();
        let guild = self.guild;
        cx.spawn(async move |this, cx| {
            let done = set_guild_icon(&server, guild, icon).await;
            let _ = this.update(cx, |this, cx| {
                this.came = Came(Some(match done {
                    Ok(()) => Ok(cx.t("guildAdmin.guildSettings.iconUpdated")),
                    Err(NotSent::Server(why)) => Err(why.text(cx.language(), None).into()),
                    Err(_) => Err(cx.t("guildAdmin.upload.failed")),
                }));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// `.guild-settings-icon`.
    fn picture(guild: &Guild, window: &mut Window, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let focus = own_focus("guild-picture".into(), window, cx).tab_stop(true);
        let has_it = focus.is_focused(window) && window.last_input_was_keyboard();
        let over = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgba(0x0000_008c))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(cx.colours().fg))
            .opacity(if has_it { 1. } else { 0. })
            .group_hover("guild-picture", |it| it.opacity(1.))
            .child(text(cx.t("guildAdmin.webhooks.change").to_uppercase()));
        let says = cx.t("guildAdmin.guildSettings.changeIcon");
        div()
            .id("guild-picture")
            .named("guild-picture")
            .group("guild-picture")
            .role(Role::Button)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(SIDE))
            .cursor_pointer()
            .on_click(cx.listener(|_, _, window, cx| Self::pick(window, cx)))
            .child(icon(guild, (SIDE, SIDE / 2., 24.), cx))
            .child(over)
            .children(ring(&focus, SIDE / 2., 0., window, cx))
    }
}

impl Render for Overview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((guild, ..)) = about(self.guild, cx) else { return div() };
        let save = Button::new("save-guild-name", cx.t("common.save"))
            .size(Size::Small)
            .called("save-guild-name")
            .disabled(self.typed(cx).is_none())
            .on_press(cx.listener(|this, _, _, cx| this.rename(cx)));
        let none = (guild.icon_version > 0).then(|| {
            let none = Button::new("no-guild-icon", cx.t("guildAdmin.guildSettings.removeIcon"));
            let none = none.kind(Kind::BlueLink).size(Size::Bare).called("no-guild-icon");
            let none = none.on_press(cx.listener(|this, _, _, cx| {
                this.change(GuildChange::NoIcon, "guildAdmin.guildSettings.iconRemoved", cx);
            }));
            // A button's words, inside of a line that isn't seen.
            let none = div().p(px(1.)).font_weight(FontWeight::MEDIUM).child(none);
            div().flex().mt(px(6.)).text_size(px(14.)).line_height(px(21.)).child(none)
        });
        let form = div()
            .flex_1()
            .min_w_0()
            .mb(px(12.))
            .child(label(cx.t("guildAdmin.addGuild.namePlaceholder"), cx).mb(px(6.)))
            .child(row(&self.name, "guild-name", save, window, cx))
            .children(none);
        let top = div().flex().items_start().gap(px(16.));
        div()
            .child(top.child(Self::picture(&guild, window, cx)).child(form))
            .children(self.came.draw(cx))
            .child(self.joins.clone())
    }
}
