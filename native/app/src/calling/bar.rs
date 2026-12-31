//! Over whoever's logged in, while there's a call or a voice channel (`VoiceBar.jsx`): how it's connected, which, and the way
//! out. Or why
//! there's none any more.

use gpui::{
    App, ClickEvent, Context, Div, Entity, FontWeight, MouseButton, Render, Role, SharedString,
    Stateful, Window, div, prelude::*, px, relative,
};
use voicaw_client::calls::{Call, InChannel, With};
use voicaw_client::guilds::Muted;
use voicaw_client::pages::Route;
use voicaw_client::theme::{Colour, DOCK_INSET, RADIUS_LG, RADIUS_MD, TEXT_MD, TEXT_SM};

use super::controls::{
    HoldToTalk, Shades, Size, button, camera, camera_words, screen, screen_words, sign,
};
use super::room::{Stage, Trouble};
use super::{Calling, group_title, name_of};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::pages::{Pages, go};
use crate::soundboard::SoundboardButton;
use crate::ui::{colour, icon, text};

pub struct Bar {
    home: Entity<Home>,
    calling: Entity<Calling>,
    hold_to_talk: Entity<HoldToTalk>,
    soundboard: Entity<SoundboardButton>,
}

impl Bar {
    pub fn new(
        home: Entity<Home>,
        calling: Entity<Calling>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&calling, |_, _, cx| cx.notify()).detach();
        let pages = Pages::of(cx);
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        let hold_to_talk = cx.new(|cx| HoldToTalk::new(calling.clone(), Size::Small, window, cx));
        let sounds = (home.clone(), calling.clone());
        let soundboard = cx.new(|cx| SoundboardButton::new(sounds.0, sounds.1, Size::Wide, cx));
        Self { home, calling, hold_to_talk, soundboard }
    }

    pub fn is_shown(&self, cx: &App) -> bool {
        let calling = self.calling.read(cx);
        calling.stage().is_some() || calling.calls().read_notice(|_| ()).is_some()
    }

    fn title(&self, call: Option<&Call>, cx: &App) -> SharedString {
        let home = self.home.read(cx);
        if let Some(InChannel { guild, channel, .. }) = self.calling.read(cx).channel() {
            let guilds = home.guilds();
            let layout = guilds.layout(guild);
            let channel = layout.and_then(|it| it.channels.iter().find(|it| it.id == channel));
            let channel =
                channel.map_or_else(|| cx.t("voice.bar.voice"), |it| it.name.clone().into());
            return match guilds.guild(guild) {
                Some(guild) => cx.t_with(
                    "voice.bar.channelInGuild",
                    &[("channel", &channel), ("guild", &guild.name)],
                ),
                None => channel,
            };
        }
        match call.map(|call| &call.with) {
            Some(With::Person(who)) => {
                cx.t_with("voice.bar.callWith", &[("name", &name_of(who, home))])
            }
            Some(With::Group { id, .. }) => {
                let name = group_title(id, home, cx).unwrap_or_else(|| cx.t("voice.bar.aGroup"));
                cx.t_with("voice.bar.callInGroup", &[("name", &name)])
            }
            None => cx.t("voice.bar.call"),
        }
    }

    fn head(&self, stage: Stage, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.side_colours();
        let is_call = self.calling.read(cx).channel().is_none();
        let (says, shade) = match stage {
            Stage::Joining => ("voice.bar.connecting", colours.warning),
            Stage::Reconnecting => ("voice.bar.reconnecting", colours.warning),
            Stage::Connected if is_call => ("voice.bar.callConnected", colours.online),
            Stage::Connected => ("voice.bar.connected", colours.online),
        };
        let shade = colour(shade);
        let signal = div()
            .flex_none()
            .size(px(32.))
            .rounded(px(RADIUS_MD))
            .flex()
            .items_center()
            .justify_center()
            .bg(shade.opacity(0.16))
            .child(sign(icon::SIGNAL, 15.).text_color(shade));
        let calling = self.calling.read(cx);
        let to = calling.route();
        let title = self.title(calling.calls().now().as_ref(), cx);
        let focus = own_focus("call-title".into(), window, cx).tab_stop(true);
        let front = colour(colours.fg);
        let title = div()
            .id("call-title")
            .named("call-title")
            .role(Role::Link)
            .aria_label(title.clone())
            .track_focus(&focus)
            .relative()
            .max_w_full()
            .text_size(px(TEXT_SM))
            .text_color(colour(colours.fg_muted))
            .cursor_pointer()
            .hover(|it| it.text_color(front).underline())
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(move |_, _, cx| to.iter().for_each(|to| go(to.clone(), cx)))
            .child(div().truncate().child(text(title)))
            .children(ring(&focus, 0., 0., window, cx));
        let state = div()
            .named_as(|| format!("voice {stage:?}"))
            .text_size(px(TEXT_MD))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(shade)
            .child(text(cx.t(says)));
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_start()
            .line_height(relative(1.3))
            .child(state)
            .child(title);
        let calls = self.calling.read(cx).calls().clone();
        let leave = move |_: &ClickEvent, _: &mut Window, _: &mut App| match is_call {
            true => drop(calls.hang_up()),
            false => drop(calls.leave_channel()),
        };
        let says = if is_call { "voice.bar.hangUp" } else { "voice.bar.disconnect" };
        let leave = self.small(("hang-up", icon::PHONE_SLASH), says, leave, window, cx);
        div().flex().items_center().gap(px(10.)).child(signal).child(words).child(leave)
    }

    /// Red under the pointer, or as every other one.
    fn small(
        &self,
        sign: (&'static str, &'static str),
        says: &'static str,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.side_colours();
        let under = if sign.1 == icon::PHONE_SLASH { colours.danger_text } else { colours.fg };
        let shades = Shades {
            front: colour(colours.fg_muted),
            behind: None,
            front_under: colour(under),
            behind_under: colour(colours.bg_elevated_hover),
        };
        button(sign, cx.t(says), Size::Small, shades, press, window, cx)
    }

    /// Opens what's written in the voice channel, or closes it.
    fn chat(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let InChannel { guild, channel, .. } = self.calling.read(cx).channel()?;
        let (here, chat) = (Route::guild(guild, Some(channel)), Route::voice_chat(guild, channel));
        let is_open = Pages::of(cx).read(cx).now() == Some(&chat);
        let is_new = !is_open && {
            let guilds = self.home.read(cx).guilds();
            let is_muted = guilds.is_muted(Muted::Channel(channel), now() / 1000);
            let mut unread = guilds.unread().iter();
            unread.any(|it| it.channel == channel && (it.mentions > 0 || !is_muted))
        };
        let colours = cx.side_colours();
        let (soft, lit) = (colour(colours.accent_soft), colour(colours.accent_text));
        let (front, muted) = (colour(colours.fg), colour(colours.fg_muted));
        let shades = match is_open {
            true => Shades { front: lit, behind: Some(soft), front_under: lit, behind_under: soft },
            false => Shades {
                front: if is_new { front } else { muted },
                behind: Some(colour(colours.bg_elevated)),
                front_under: front,
                behind_under: colour(colours.bg_elevated_hover),
            },
        };
        let dot = is_new.then(|| {
            div()
                .named("bar-chat-new")
                .absolute()
                .top(px(5.))
                .right(px(5.))
                .size(px(6.))
                .rounded_full()
                .bg(colour(colours.unread))
        });
        let says = cx.t(if is_open { "voice.bar.closeChat" } else { "voice.bar.openChat" });
        let to = if is_open { here } else { chat };
        let press = move |_: &ClickEvent, _: &mut Window, cx: &mut App| go(to.clone(), cx);
        let sign = ("bar-chat", icon::MESSAGE);
        let button = button(sign, says, Size::Wide, shades, press, window, cx);
        Some(button.role(Role::Link).children(dot))
    }

    /// What else can be done in it.
    fn actions(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let camera = camera(&self.calling, Size::Wide, window, cx);
        let screen = screen(&self.calling, Size::Wide, window, cx);
        let chat = self.chat(window, cx);
        let sounds = self.soundboard.read(cx).is_shown(cx);
        let sounds = sounds.then(|| self.soundboard.clone().into_any_element());
        let all = chat.into_iter().chain(camera).chain(screen);
        let all: Vec<_> = all.map(IntoElement::into_any_element).chain(sounds).collect();
        let each = |it| div().flex_1().child(it);
        (!all.is_empty())
            .then(|| div().flex().gap(px(6.)).mt(px(10.)).children(all.into_iter().map(each)))
    }

    /// Why our screen isn't shared.
    fn screen_trouble(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let words = screen_words(self.calling.read(cx).screen_trouble()?);
        let ids = ("bar-screen-trouble", "dismiss-screen-trouble");
        Some(self.dismissed(ids, words, Calling::dismiss_screen_trouble, window, cx))
    }

    /// Why our camera isn't on.
    fn camera_trouble(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let words = camera_words(self.calling.read(cx).camera_trouble()?);
        let ids = ("bar-camera-trouble", "dismiss-camera-trouble");
        Some(self.dismissed(ids, words, Calling::dismiss_camera_trouble, window, cx))
    }

    /// What goes wrong, until it's been read.
    fn dismissed(
        &self,
        (id, button): (&'static str, &'static str),
        words: &'static str,
        dismiss: fn(&mut Calling, &mut Context<Calling>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let calling = self.calling.clone();
        let press = move |_: &ClickEvent, _: &mut Window, cx: &mut App| calling.update(cx, dismiss);
        let dismiss = self.small((button, icon::XMARK), "voice.bar.dismiss", press, window, cx);
        let words = trouble(id, cx.t(words), cx).mt_0().flex_1().min_w_0();
        div().flex().items_center().gap(px(8.)).child(words).child(dismiss)
    }

    /// Why there's no call any more.
    fn notice(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let calls = self.calling.read(cx).calls().clone();
        let language = cx.language();
        let words: SharedString = calls.read_notice(|notice| notice.text(language))?.into();
        let press = move |_: &ClickEvent, _: &mut Window, _: &mut App| calls.dismiss_notice();
        let sign = ("dismiss-notice", icon::XMARK);
        let dismiss = self.small(sign, "voice.bar.dismiss", press, window, cx);
        let colours = cx.side_colours();
        let warns =
            icon(icon::TRIANGLE_EXCLAMATION).size(px(16. * icon::wide(icon::TRIANGLE_EXCLAMATION)));
        let row = div()
            .id("call-notice")
            .named("call-notice")
            .role(Role::Status)
            .aria_label(words.clone())
            .flex()
            .items_center()
            .gap(px(8.))
            .child(warns.text_color(colour(colours.warning)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(colour(colours.fg_muted))
                    .child(text(words)),
            )
            .child(dismiss);
        Some(row)
    }
}

fn microphone_words(why: Trouble) -> &'static str {
    match why {
        Trouble::Blocked => "voice.errors.micBlocked",
        Trouble::Missing => "voice.errors.noMic",
        Trouble::Failed => "voice.errors.micFailed",
    }
}

/// What goes wrong.
fn trouble(id: &'static str, words: SharedString, cx: &App) -> Stateful<Div> {
    line(id, words, cx.side_colours().warning)
}

fn line(id: &'static str, words: SharedString, shade: Colour) -> Stateful<Div> {
    div()
        .id(id)
        .named(id)
        .role(Role::Status)
        .aria_label(words.clone())
        .mt(px(4.))
        .text_size(px(12.))
        .text_color(colour(shade))
        .child(text(words))
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let calling = self.calling.read(cx);
        let now = calling.now();
        let inside = match calling.stage() {
            Some(stage) => {
                let head = self.head(stage, window, cx);
                let why =
                    now.as_ref().and_then(|now| now.trouble).map(|why| cx.t(microphone_words(why)));
                let trouble = why.map(|words| trouble("call-trouble", words, cx));
                let sharing = now.as_ref().is_some_and(|now| now.has_screen).then(|| {
                    line("bar-sharing", cx.t("voice.bar.sharing"), cx.side_colours().online)
                });
                let is_silent =
                    stage == Stage::Connected && now.as_ref().is_some_and(|now| !now.allowed.voice);
                let no_speaking = is_silent.then(|| {
                    line("bar-no-speaking", cx.t("voice.bar.noSpeak"), cx.side_colours().fg_muted)
                });
                div()
                    .child(head)
                    .children(self.actions(window, cx))
                    .child(self.hold_to_talk.clone())
                    .children(trouble)
                    .children(sharing)
                    .children(self.screen_trouble(window, cx))
                    .children(self.camera_trouble(window, cx))
                    .children(no_speaking)
            }
            None => match self.notice(window, cx) {
                Some(notice) => div().child(notice),
                None => return div().into_any_element(),
            },
        };
        let colours = cx.side_colours();
        // One card with what's under it, a line between them.
        div()
            .id("call-bar")
            .named("call-bar")
            .role(Role::Group)
            .aria_label(cx.t("voice.bar.label"))
            .mx(px(DOCK_INSET))
            .p(px(10.))
            .border_1()
            .border_b_0()
            .border_color(colour(colours.border_dark))
            .rounded_t(px(RADIUS_LG))
            .bg(colour(colours.bg_subtle))
            .text_color(colour(colours.fg))
            .child(inside)
            .into_any_element()
    }
}
