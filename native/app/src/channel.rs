//! A guild's page (`GuildView.jsx`): the header of the channel that's open, and what's written in it. A guild can be read by the
//! server.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, DismissEvent, Div, Entity, FocusHandle, Focusable, FontWeight, Pixels,
    Render, Role, SharedString, Stateful, Subscription, Window, div, prelude::*, px, relative, rgb,
};
use voicaw_client::guilds::{self, Muted};
use voicaw_client::pages::Route;
use voicaw_client::permissions::{ChannelType, Permissions};
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::{HEADER_HEIGHT, Theme};

use crate::assets::icon;
use crate::calling::channel_page;
use crate::channels::{GOLD, sign_of};
use crate::clock::now;
use crate::failed::Failed;
use crate::guild_menus::mute_menu;
use crate::header_button::{Is, Under, header_button};
use crate::home::Home;
use crate::look::Looks;
use crate::members::MemberList;
use crate::menu;
use crate::named::Named;
use crate::pages::Pages;
use crate::session::Sessions;
use crate::talk::search::Finder;
use crate::talk::{Talk, guild_finder};
use crate::threads::ThreadPane;
use crate::ui::{TEXT, colour, icon, placed, text, tip};

const SIGN: f32 = 18.;

pub struct ChannelPage {
    home: Entity<Home>,
    sessions: Entity<Sessions>,
    guild: i64,
    /// None: the guild has none, or it isn't known yet which it opens at.
    channel: Option<i64>,
    talk: Option<Talk>,
    /// Of a voice channel, whoever's in it.
    voice: Option<Entity<channel_page::ChannelPage>>,
    failed: Option<Entity<Failed>>,
    /// Searches all of the guild: what it found stays from one channel to the next.
    finder: Option<Entity<Finder>>,
    /// How long a message may be.
    longest: usize,
    /// The one that's open beside it, or in its place.
    thread: Option<Entity<ThreadPane>>,
    is_thread_full: bool,
    /// Beside the chat, unless somebody doesn't want it there.
    members: Option<Entity<MemberList>>,
    /// Where the bell is, and its menu while that's open.
    bell: Rc<Cell<Bounds<Pixels>>>,
    muting: Option<Subscription>,
    /// While there's no chat.
    focus: FocusHandle,
}

impl ChannelPage {
    pub fn new(
        home: Entity<Home>,
        (guild, channel): (i64, Option<i64>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe_in(&home, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.observe_in(&sessions, window, |this, _, window, cx| this.look(window, cx)).detach();
        let pages = Pages::of(cx);
        cx.observe_in(&pages, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.subscribe(&home, |this, _, news: &Rc<News>, cx| {
            if let Some(talk) = &this.talk {
                talk.hear(news, cx);
            }
        })
        .detach();
        let mut this = Self {
            home,
            sessions,
            guild,
            channel,
            talk: None,
            voice: None,
            failed: None,
            finder: None,
            longest: 0,
            thread: None,
            is_thread_full: false,
            members: None,
            bell: Rc::default(),
            muting: None,
            focus: cx.focus_handle(),
        };
        this.look(window, cx);
        this
    }

    /// None until what's in the guild is known, or if it isn't there any more.
    fn channel(&self, cx: &App) -> Option<guilds::Channel> {
        let guilds = self.home.read(cx).guilds();
        guilds.layout(self.guild)?.channel(self.channel?).cloned()
    }

    /// Something's different: the channel, what may be done there, who's called what, or what this device has.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        self.turn_channel(window, cx);
        let (config, home) = (self.sessions.read(cx).shared_config(), self.home.read(cx));
        let Some(chats) = home.chats().map(|opened| opened.chats.clone()) else {
            // Nothing can be kept on this device, so there are no chats either.
            if self.failed.is_none()
                && let Some(trouble) = home.trouble()
            {
                let problem = Problem::chat(trouble, cx.language());
                let title = cx.t("errors.titles.loadMessages");
                self.failed = Some(cx.new(|cx| Failed::pane(problem, window, cx).title(title)));
            }
            return;
        };
        self.failed = None;
        // The others have pages of their own. One that isn't for everybody has to be asked about first.
        let is_shown = |it: &guilds::Channel| {
            matches!(it.kind, ChannelType::Text | ChannelType::Voice) && !it.nsfw
        };
        let Some(channel) = self.channel(cx).filter(is_shown) else {
            (self.talk, self.voice, self.members, self.thread) = (None, None, None, None);
            return;
        };
        if channel.kind == ChannelType::Voice {
            (self.talk, self.thread, self.is_thread_full) = (None, None, false);
            self.look_at_voice(channel.id, window, cx);
            self.look_beside(channel.id, window, cx);
            return;
        }
        self.voice = None;
        let had_keyboard = self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.read(cx).focus_handle(cx).contains_focused(window, cx));
        self.turn_thread(channel.id, window, cx);
        if self.is_thread_full {
            // It has the page: the channel isn't read meanwhile.
            (self.talk, self.members, self.finder) = (None, None, None);
            return;
        }
        let name = SharedString::from(format!("#{}", channel.name));
        let longest = config.longest_message;
        if self.talk.is_none() || self.longest != longest {
            self.longest = longest;
            let (of, chat) = (Route::guild(self.guild, self.channel), chats.channel(channel.id));
            let empty = "guilds.view.welcome";
            let before = window.focused(cx).filter(|_| self.thread.is_some());
            self.talk = Talk::new(&self.home, of, chat, name.clone(), empty, window, cx);
            // The thread keeps the keyboard.
            if let Some(before) = before {
                window.focus(&before, cx);
            }
        }
        self.look_beside(channel.id, window, cx);
        let Some(talk) = &self.talk else { return };
        talk.set_config(&config);
        let may_write = channel.my_permissions.has(Permissions::SEND_MESSAGES);
        let closed =
            (!may_write).then(|| cx.t_with("guilds.view.cantSend", &[("name", &channel.name)]));
        talk.faces_changed(name, closed, cx);
        if had_keyboard && self.thread.is_none() {
            window.focus(&talk.focus_handle(cx), cx);
        }
    }

    fn look_at_voice(&mut self, channel: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.as_ref().is_some_and(|voice| voice.read(cx).channel() == channel) {
            return;
        }
        let Some(calling) = self.home.read(cx).calling().cloned() else { return };
        let (home, at) = (self.home.clone(), (self.guild, channel));
        let had_keyboard = self.focus.contains_focused(window, cx);
        let voice = cx.new(|cx| channel_page::ChannelPage::new(home, calling, at, window, cx));
        if had_keyboard {
            window.focus(&voice.focus_handle(cx), cx);
        }
        self.voice = Some(voice);
    }

    /// Who's in the guild, and its search.
    fn look_beside(&mut self, channel: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.members.is_none() {
            let (home, guild) = (self.home.clone(), self.guild);
            self.members = Some(cx.new(|cx| MemberList::new(home, guild, channel, cx)));
        }
        let guild = self.home.read(cx).guilds().guild(self.guild).map(|it| it.name.clone());
        let guild = SharedString::from(guild.unwrap_or_default());
        match &self.finder {
            Some(finder) => finder.update(cx, |finder, cx| finder.faces_changed(&guild, cx)),
            None => self.finder = guild_finder(&self.home, self.guild, guild, window, cx),
        }
    }

    /// To another channel, if that's open now.
    fn turn_channel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = match Pages::of(cx).read(cx).now() {
            Some(Route::Guild { guild, channel, .. }) if *guild == self.guild => *channel,
            // This page is on its way out.
            _ => return,
        };
        if now == self.channel {
            return;
        }
        // The next one is ready to be written in, if there is any writing there.
        if self.focus_handle(cx).contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        self.channel = now;
        (self.talk, self.voice, self.members, self.thread) = (None, None, None, None);
        (self.is_thread_full, self.muting) = (false, None);
    }

    /// What's open beside it now.
    fn turn_thread(&mut self, channel: i64, window: &mut Window, cx: &mut Context<Self>) {
        let (open, is_full) = match Pages::of(cx).read(cx).now() {
            Some(Route::Guild { guild, channel: Some(of), thread, is_full })
                if (*guild, *of) == (self.guild, channel) =>
            {
                (*thread, *is_full)
            }
            // This page is on its way out.
            _ => return,
        };
        self.is_thread_full = is_full && open.is_some();
        let Some(id) = open else {
            self.thread = None;
            return;
        };
        match &self.thread {
            Some(thread) if thread.read(cx).id() == id => {
                thread.update(cx, |thread, cx| thread.set_full(is_full, cx));
            }
            _ => {
                let (home, of) = (self.home.clone(), (self.guild, channel, id));
                self.thread = Some(cx.new(|cx| ThreadPane::new(home, of, is_full, window, cx)));
            }
        }
    }

    fn show_mute_menu(
        &mut self,
        channel: &guilds::Channel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = mute_menu(self.guild, channel, self.bell.get(), window, cx) else {
            return;
        };
        self.muting = Some(cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.muting = None;
            cx.notify();
        }));
        menu::show(menu, window, cx);
        cx.notify();
    }

    /// Of a channel, with a lock if it's not for everybody in the guild.
    fn sign(channel: &guilds::Channel, cx: &App) -> Stateful<Div> {
        let (colours, sign) = (cx.colours(), sign_of(channel.kind));
        let muted = colour(colours.fg_muted);
        let shade = if cx.theme() == Theme::Christmas { rgb(GOLD).into() } else { muted };
        let lock = channel.private.then(|| {
            div()
                .absolute()
                .right(px(-4.))
                .top(px(-3.))
                .p(px(1.))
                .rounded(px(2.))
                .bg(colour(colours.bg_subtle))
                .child(icon(icon::LOCK).size(px(0.55 * SIGN)).text_color(shade))
        });
        let private = channel.private.then(|| cx.t("guilds.channelIcon.privateChannel"));
        div()
            .id("sign")
            .flex_none()
            .relative()
            .w(px(SIGN * 1.25))
            .flex()
            .justify_center()
            .when_some(private, |it, says| it.tooltip(tip(says)))
            .child(icon(sign).size(px(SIGN * icon::wide(sign))).text_color(shade))
            .children(lock)
    }

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (colours, channel) = (cx.colours(), self.channel(cx));
        let header = div()
            .id("header")
            .named("chat-header")
            .role(Role::Heading)
            .aria_level(4)
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .pl(px(16.))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(colour(colours.border_dark));
        let Some(channel) = channel else { return header };
        let name = SharedString::from(channel.name.clone());
        let danger = colour(colours.danger);
        let nsfw = channel.nsfw.then(|| {
            div()
                .id("nsfw")
                .flex_none()
                .ml(px(8.))
                .px(px(5.))
                .border_1()
                .border_color(danger)
                .rounded(px(4.))
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(FontWeight::BOLD)
                .text_color(danger)
                .tooltip(tip(cx.t("guilds.view.nsfwHint")))
                .child(text(cx.t("guilds.view.nsfw")))
        });
        let topic = channel.topic.clone().filter(|topic| !topic.is_empty()).map(|topic| {
            let line = div().flex_none().w(px(1.)).h(px(24.)).mx(px(4.));
            let topic = SharedString::from(topic);
            let words = div()
                .id("topic")
                .named("topic")
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.))
                .text_color(colour(colours.fg_muted))
                .tooltip(tip(topic.clone()))
                .child(text(topic));
            [line.bg(colour(colours.border_light)).into_any_element(), words.into_any_element()]
        });
        // Without one, the buttons are at the end all the same.
        let room = topic.is_none().then(|| div().flex_1());
        let is_muted =
            self.home.read(cx).guilds().is_muted(Muted::Channel(channel.id), now() / 1000);
        let (sign, label) = match is_muted {
            true => (icon::BELL_SLASH, "guilds.view.unmuteChannel"),
            false => (icon::BELL, "guilds.view.muteChannel"),
        };
        let under = Under::Channel(is_muted.then_some(colours.danger_text));
        let is = if self.muting.is_some() { Is::On } else { Is::Off };
        let label = cx.t(label);
        let press = cx.listener(move |this, _, window, cx| {
            this.show_mute_menu(&channel, window, cx);
        });
        let bell = header_button(
            ("mute-channel", sign),
            (label.clone(), label),
            is,
            under,
            press,
            window,
            cx,
        );
        let pins = self.talk.as_ref().map(|talk| div().ml(px(2.)).child(talk.pins().clone()));
        let threads = self.talk.as_ref().and_then(Talk::threads);
        let threads = threads.map(|threads| div().ml(px(2.)).child(threads.clone()));
        let members = self.members.is_some().then(|| self.members_button(window, cx));
        header
            .aria_label(name.clone())
            .child(self.channel(cx).map_or_else(|| div().id("sign"), |it| Self::sign(&it, cx)))
            .child(
                div()
                    .flex_none()
                    .text_size(px(16.))
                    .line_height(relative(1.2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(name)),
            )
            .children(nsfw)
            .children(topic.into_iter().flatten())
            .children(room)
            .child(bell.child(placed(&self.bell)))
            .children(pins)
            .children(threads)
            .children(members)
            .children(self.finder.clone().map(|it| div().flex_none().ml(px(6.)).child(it)))
    }

    fn members_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        // A thread's in their place.
        let is_shown = !cx.settings().hides_guild_members && self.thread.is_none();
        let label =
            cx.t(if is_shown { "guilds.view.hideMembers" } else { "guilds.view.showMembers" });
        let press = cx.listener(|_, _, _, cx| {
            cx.change_settings(|it| it.hides_guild_members = !it.hides_guild_members);
            cx.notify();
        });
        let sign = ("show-members", icon::USERS);
        let is = if is_shown { Is::On } else { Is::Off };
        let label = (label.clone(), label);
        header_button(sign, label, is, Under::Channel(None), press, window, cx).ml(px(2.))
    }

    /// Why there's nothing to see, if that's known.
    fn placeholder(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let home = self.home.read(cx);
        let is_empty = home.guilds().layout(self.guild).map(|it| it.channels.is_empty());
        let words: SharedString = match is_empty {
            Some(true) => cx.t("guilds.view.noChannels"),
            Some(false) => return None,
            None => match home.guild_trouble(self.guild)? {
                why if why.status == Some(404) => cx.t("guilds.view.notFound"),
                why => Problem::server(why, cx.language()).text.into(),
            },
        };
        let words = div()
            .id("placeholder")
            .named("placeholder")
            .role(Role::Status)
            .aria_label(words.clone())
            .p(px(16.))
            .text_center()
            .text_color(colour(cx.colours().fg_muted))
            .child(text(words));
        Some(div().flex_1().flex().items_center().justify_center().child(words))
    }
}

impl Focusable for ChannelPage {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if let Some(thread) = &self.thread {
            return thread.focus_handle(cx);
        }
        if let Some(voice) = &self.voice {
            return voice.focus_handle(cx);
        }
        self.talk.as_ref().map_or_else(|| self.focus.clone(), |talk| talk.focus_handle(cx))
    }
}

impl Render for ChannelPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let failed = self.failed.clone().map(IntoElement::into_any_element);
        let inside = self.talk.as_ref().map(|talk| talk.pane().clone().into_any_element());
        let inside = inside.or_else(|| self.voice.clone().map(IntoElement::into_any_element));
        let placeholder = self.placeholder(cx).map(IntoElement::into_any_element);
        let is_open = self.talk.is_some() || self.voice.is_some();
        let header = is_open.then(|| self.header(window, cx));
        let hides = self.thread.is_some() || cx.settings().hides_guild_members;
        let members = self.members.clone().filter(|_| !hides);
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(!is_open && self.thread.is_none(), |it| it.track_focus(&self.focus))
            .bg(colour(cx.colours().bg_subtle))
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .text_color(colour(cx.colours().fg))
            .children(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!self.is_thread_full, |it| {
                        it.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .flex()
                                .flex_col()
                                .children(failed.or(inside).or(placeholder)),
                        )
                    })
                    .children(self.thread.clone())
                    .children(members),
            )
    }
}
