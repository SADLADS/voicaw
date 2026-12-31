//! What's said with somebody or in a group, inside its page (`Dm.jsx`, `GroupDm.jsx`): the chat, who's in it, and what's done
//! with what's pressed there that the chat can't do itself.

mod around;
mod days;
pub mod panel;
mod pins;
pub mod search;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AsyncApp, Div, Entity, FocusHandle, Focusable, FontWeight, Role, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use voicaw_client::attachment::is_pdf;
use voicaw_client::chat::{Chat, Group, Message, Onward};
use voicaw_client::editor::Names;
use voicaw_client::pages::Route;
use voicaw_client::server::{Config, News};
use voicaw_client::theme::RADIUS_MD;

use crate::card::{self, Side, Who};
use crate::channels::sign_of;
use crate::chat_pane::ChatPane;
use crate::epub;
use crate::form::open_link;
use crate::forward::{self, Picture, Place, forward};
use crate::home::Home;
use crate::known::Author;
use crate::look::Looks;
use crate::message_text::Target;
use crate::messages::Told;
use crate::named::Named;
use crate::pages::{Pages, Wanted, go};
use crate::pdf;
use crate::person_menu::show_menu;
use crate::picture_menu;
use crate::report_dialog::{self, Writer, show_report_dialog};
use crate::safety::webhook_menu;
use crate::session::Sessions;
use crate::threads::{self, ThreadList, ThreadStart};
use crate::ui::{colour, text};
use crate::viewer;

pub use around::Between;
use pins::Pins;
use search::{Finder, Of};

pub struct Talk {
    around: Rc<Between>,
    pane: Entity<ChatPane>,
    pins: Entity<Pins>,
    finder: Entity<Finder>,
    /// Of a guild's channel.
    threads: Option<Entity<ThreadList>>,
    does: Rc<Does>,
    _wanted: Subscription,
}

/// Who there is and what they're called, for one of the chats. None if they've logged out meanwhile.
pub fn around(
    home: &Entity<Home>,
    of: Route,
    name: SharedString,
    cx: &mut App,
) -> Option<Rc<Between>> {
    let sessions = Sessions::of(cx);
    let (there, sessions) = (home.read(cx), sessions.read(cx));
    let (opened, server) = (there.chats()?, sessions.server()?);
    let (asks, later) = (home.downgrade(), cx.to_async());
    // It's found out while a message is drawn: not before that's done.
    let seek = move || {
        let asks = asks.clone();
        let seeks = async move |cx: &mut AsyncApp| {
            let _ = asks.update(cx, Home::seek_channels);
        };
        later.spawn(seeks).detach();
    };
    Some(Rc::new(Between {
        directory: there.shared_directory(),
        guilds: there.shared_guilds(),
        of,
        place: server.place().clone(),
        used: opened.used.clone(),
        gifs: opened.gifs.clone(),
        config: RefCell::new(sessions.shared_config()),
        name: RefCell::new(name),
        label: RefCell::default(),
        seek: Box::new(seek),
    }))
}

/// The box that searches all of a guild. None if they've logged out meanwhile.
pub fn guild_finder(
    home: &Entity<Home>,
    guild: i64,
    name: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Finder>> {
    let of = Route::guild(guild, None);
    let around = around(home, of.clone(), name.clone(), cx)?;
    let chats = home.read(cx).chats()?.chats.clone();
    let does = Does { home: home.clone(), of, around: around.clone() };
    let finder = cx.new(|cx| Finder::new(Of::Guild(guild, chats), around, &name, window, cx));
    window
        .subscribe(&finder, cx, move |_, told, window, cx| does.told(told, false, window, cx))
        .detach();
    Some(finder)
}

impl Talk {
    /// None if they've logged out meanwhile. `empty`: what's said when there's nothing in it, with a bot's or a channel's name
    /// in it.
    pub fn new(
        home: &Entity<Home>,
        of: Route,
        chat: Chat,
        name: SharedString,
        empty: &'static str,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        let around = around(home, of.clone(), name.clone(), cx)?;
        let longest = around.config.borrow().longest_message;
        let with = around.clone();
        let empty = move |cx: &App| {
            let name = match with.of {
                Route::Guild { channel, .. } => {
                    with.channel(&channel.unwrap_or_default().to_string())
                }
                _ => with.bot().and_then(|bot| with.person(&bot.to_string())),
            };
            cx.t_with(empty, &[("name", &name.unwrap_or_default())])
        };
        let known = around.clone();
        let pane =
            cx.new(|cx| ChatPane::new(chat, known, name.clone(), empty, longest, window, cx));
        let does = Rc::new(Does { home: home.clone(), of, around: around.clone() });
        let messages = pane.read(cx).messages().clone();
        let pins = cx.new(|cx| Pins::new(messages.clone(), around.clone(), cx));
        let also = does.clone();
        window
            .subscribe(&pins, cx, move |_, told, window, cx| also.told(told, false, window, cx))
            .detach();
        let finder =
            cx.new(|cx| Finder::new(Of::Chat(messages), around.clone(), &name, window, cx));
        let also = does.clone();
        window
            .subscribe(&finder, cx, move |_, told, window, cx| also.told(told, false, window, cx))
            .detach();
        let threads = match around.of {
            Route::Guild {
                guild, channel: Some(channel), thread: None, has_chat: false, ..
            } => {
                let known = around.clone();
                Some(cx.new(|cx| ThreadList::new((guild, channel), known, cx)))
            }
            _ => None,
        };
        // The page has them.
        let weak = (pins.downgrade(), threads.as_ref().map(Entity::downgrade));
        let also = does.clone();
        window
            .subscribe(&pane, cx, move |_, told, window, cx| match told {
                Told::Pressed(_, Target::Pins) => {
                    let _ = weak.0.update(cx, Pins::show);
                }
                Told::Pressed(_, Target::Threads) => {
                    if let Some(threads) = &weak.1 {
                        let _ = threads.update(cx, ThreadList::show);
                    }
                }
                told => also.told(told, true, window, cx),
            })
            .detach();
        let pages = Pages::of(cx);
        let (messages, of) = (pane.read(cx).messages().downgrade(), around.of.clone());
        let bring = move |pages: Entity<Pages>, cx: &mut App| {
            if let Some(message) = pages.update(cx, |pages, _| pages.wanted(&of)) {
                let _ = messages.update(cx, |chat, cx| chat.find(message, cx));
            }
        };
        bring(pages.clone(), cx);
        let wanted = cx.subscribe(&pages, move |pages, _: &Wanted, cx| bring(pages, cx));
        Some(Self { around, pane, pins, finder, threads, does, _wanted: wanted })
    }

    /// What's above the first message, if it's a thread.
    pub fn set_start(&self, start: &Entity<ThreadStart>, window: &mut Window, cx: &mut App) {
        let does = self.does.clone();
        window
            .subscribe(start, cx, move |_, told, window, cx| does.told(told, false, window, cx))
            .detach();
        let messages = self.pane.read(cx).messages().clone();
        messages.update(cx, |chat, cx| chat.set_start(start.clone().into(), cx));
    }

    pub fn known(&self) -> &Rc<Between> {
        &self.around
    }

    /// Likewise, with the channel's threads.
    pub fn threads(&self) -> Option<&Entity<ThreadList>> {
        self.threads.as_ref()
    }

    pub fn pane(&self) -> &Entity<ChatPane> {
        &self.pane
    }

    /// The button for the header, with what's pinned under it.
    pub fn pins(&self) -> &Entity<Pins> {
        &self.pins
    }

    /// The box for the header that searches it, after its buttons, with what's found under it.
    pub fn finder(&self) -> &Entity<Finder> {
        &self.finder
    }

    /// Whatever the server tells.
    pub fn hear(&self, news: &Rc<News>, cx: &mut App) {
        self.pane.update(cx, |pane, cx| pane.told(news, cx));
    }

    /// Says whether pictures are somewhere else now.
    pub fn set_config(&self, config: &Rc<Config>) -> bool {
        let before = self.around.config.replace(config.clone());
        before.s3_endpoint != config.s3_endpoint
    }

    /// Somebody's called something else or looks different, or it's another chat to write in. `closed`: why nothing can be
    /// written there.
    pub fn faces_changed(&self, name: SharedString, closed: Option<SharedString>, cx: &mut App) {
        let label = cx.t_with("chat.composer.messagePlaceholder", &[("name", &name)]);
        self.around.label.replace(label);
        self.around.name.replace(name.clone());
        self.finder.update(cx, |finder, cx| finder.faces_changed(&name, cx));
        self.pane.update(cx, |pane, cx| {
            pane.faces_changed(name, cx);
            pane.set_closed(closed, cx);
        });
        self.pins.update(cx, Pins::faces_changed);
        if let Some(threads) = &self.threads {
            threads.update(cx, |_, cx| cx.notify());
        }
    }

    /// None if it isn't a group.
    pub fn group(&self, cx: &App) -> Option<Arc<Group>> {
        self.pane.read(cx).messages().read(cx).chat().as_group()
    }
}

/// What the chat asks its page for.
struct Does {
    home: Entity<Home>,
    /// Which conversation it is.
    of: Route,
    around: Rc<Between>,
}

impl Does {
    /// Where the web app shows a message's pictures, by what they're stored as: `imageLinkIn` in `imageLink.js`.
    fn place(&self, message: &Message, cx: &App) -> Option<Rc<str>> {
        let home = self.home.read(cx);
        let id = message.id.stored()?;
        let chat = match self.of {
            Route::Notes => "notes".to_owned(),
            _ => home.chat_of(&self.of)?,
        };
        let origin = self.around.place.api().origin().ascii_serialization();
        let (path, me) = (self.of.path(), home.directory().me());
        let and = if path.contains('?') { '&' } else { '?' };
        Some(format!("{origin}{path}{and}in={chat}&message={id}&as={me}").into())
    }

    /// `is_in_chat`: not in a list of messages beside it.
    fn told(&self, told: &Told, is_in_chat: bool, window: &mut Window, cx: &mut App) {
        let place = |message, cx: &App| is_in_chat.then(|| self.place(message, cx)).flatten();
        match told {
            Told::Read => {
                self.home.update(cx, |home, cx| home.change(|it| it.read(&self.of), cx));
            }
            Told::Forward(what) => self.forward(what, window, cx),
            Told::Report(message) => self.report(message, window, cx),
            Told::Thread(from) => {
                if let Some(channel) = self.around.in_guild() {
                    threads::start(channel, from.as_deref(), window, cx);
                }
            }
            Told::Pressed(_, Target::Thread(id)) => {
                if let Some((guild, channel)) = self.around.in_guild() {
                    threads::open(guild, channel, *id, cx);
                }
            }
            Told::Pressed(_, Target::Link(link)) => open_link(&link.address, cx),
            Told::Pressed(_, Target::Page(path)) => self.go_to(path, cx),
            Told::Pressed(_, Target::Channel(id)) => {
                if let Some(route) = self.around.way_to(id) {
                    go(route, cx);
                }
            }
            Told::Pressed(message, Target::Gallery(all)) => {
                viewer::open(all.clone(), place(message, cx), window, cx);
            }
            Told::Pressed(message, Target::PictureMenu(shot, at)) => {
                picture_menu::show(shot, place(message, cx), *at, window, cx);
            }
            Told::Pressed(_, Target::Document(of, name)) if is_pdf(&of.kind, name) => {
                pdf::reader::open(of, name.clone(), window, cx);
            }
            Told::Pressed(_, Target::Document(of, name)) => {
                epub::reader::open(of, name.clone(), window, cx);
            }
            Told::Pressed(message, Target::Card(at)) => {
                let place = Rc::new(Cell::new(*at));
                card::open(self.author(message), &place, Side::Right, window, cx);
            }
            Told::Pressed(message, Target::PersonMenu(whom, at)) => {
                let webhook = message.plain.as_ref().and_then(|plain| plain.webhook.as_ref());
                match webhook.filter(|_| whom.is_none()) {
                    Some(webhook) => webhook_menu(webhook.id, &message.by_name, *at, window, cx),
                    None => {
                        let whom = whom.unwrap_or(message.by);
                        show_menu(&self.home, whom, self.guild(), *at, window, cx);
                    }
                }
            }
            // The chat has done the rest.
            _ => {}
        }
    }

    fn guild(&self) -> Option<i64> {
        match self.of {
            Route::Guild { guild, .. } => Some(guild),
            _ => None,
        }
    }

    fn author(&self, message: &Message) -> Who {
        let webhook = message.plain.as_ref().and_then(|plain| plain.webhook.as_ref());
        match webhook {
            Some(webhook) => Who::Webhook {
                name: message.by_name.to_string().into(),
                picture: webhook.picture.clone(),
            },
            None => Who::Person { id: message.by, guild: self.guild() },
        }
    }

    /// `path`: of the app's own pages, as a link has it.
    fn go_to(&self, path: &str, cx: &mut App) {
        if path.trim_end_matches('/') == "/dm" {
            let first = self.home.read(cx).directory().first();
            return go(first, cx);
        }
        if let Some(route) = Route::read(path) {
            return go(route, cx);
        }
        // It's only in today's app so far.
        let origin = self.around.place.api().origin().ascii_serialization();
        open_link(&format!("{origin}{path}"), cx);
    }

    fn forward(&self, what: &Onward, window: &mut Window, cx: &mut App) {
        self.home.update(cx, Home::ask_all_guilds);
        let (home, around) = (self.home.clone(), self.around.clone());
        let places = move |cx: &App| {
            let store = around.config.borrow().s3_endpoint.clone();
            places(home.read(cx), &store, cx)
        };
        let home = self.home.clone();
        let pick = move |route: &Route, what: Onward, _: &mut Window, cx: &mut App| {
            let there = home.read(cx);
            let Some((opened, chat)) = there.chats().zip(there.chat_of(route)) else { return };
            opened.chats.set_onward(&chat, Some(what));
            go(route.clone(), cx);
        };
        let is_encrypted = !self.of.is_in_guild();
        forward(what.clone(), is_encrypted, &*self.around, places, pick, window, cx);
    }

    /// To whoever runs the server.
    fn report(&self, message: &Message, window: &mut Window, cx: &mut App) {
        let Some(id) = message.id.stored() else { return };
        let text = message.body.text().cloned().unwrap_or_default();
        if self.of.is_in_guild() {
            let webhook = message.plain.as_ref().and_then(|plain| plain.webhook.as_ref());
            let by = webhook.map_or(Writer::Person(message.by), |it| Writer::Webhook(it.id));
            let target = report_dialog::Target::InGuild { message: id, by };
            let name = Author::of(message, &*self.around).name.unwrap_or_default().to_string();
            return show_report_dialog(target, name, window, cx);
        }
        let group = if let Route::Group(id) = &self.of { Some(Arc::from(&**id)) } else { None };
        let target = report_dialog::Target::Message { group, message: id, by: message.by, text };
        let name = self.home.read(cx).directory().name(message.by).to_owned();
        show_report_dialog(target, name, window, cx);
    }
}

impl Focusable for Talk {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.pane.focus_handle(cx)
    }
}

/// Where a message can be sent on to: one's own notes, people and groups, and channels they may write in.
fn places(home: &Home, store: &str, cx: &App) -> Vec<Place> {
    let directory = home.directory();
    let place = |route: Route| {
        let (name, username, picture) = match &route {
            Route::Direct(id) => {
                let profile = directory.profile(*id)?;
                let face = home.picture(*id, forward::PICTURE, store);
                let username = Some(profile.username.clone());
                (profile.name().to_owned().into(), username, Picture::Person(*id, face))
            }
            Route::Group(id) => {
                let group = directory.group(id)?;
                let face = home.group_picture(id, forward::PICTURE);
                let name = directory.group_title(group, cx.language()).into();
                (name, None, Picture::Group(face, group.members.len()))
            }
            _ => (cx.t("chat.notes.title"), None, Picture::Notes),
        };
        Some(Place { route, name, username, guild: None, picture })
    };
    let chats = [Route::Notes].into_iter().chain(directory.destinations());
    let mut all: Vec<_> = chats.filter_map(place).collect();
    let guilds = home.guilds();
    let channels = guilds.destinations().map(|(guild, channel)| Place {
        route: Route::guild(guild.id, Some(channel.id)),
        name: channel.name.clone().into(),
        username: None,
        guild: Some(guild.name.clone().into()),
        picture: Picture::Channel(sign_of(channel.kind)),
    });
    // Not those that can't be shown yet.
    all.extend(channels.filter(|place| home.chat_of(&place.route).is_some()));
    all
}

/// Above a chat, or in its place: somebody's keys aren't what they were. `more`: what can be done about it.
pub fn key_warning(
    title: Option<SharedString>,
    body: SharedString,
    more: Option<AnyElement>,
    cx: &App,
) -> Div {
    let colours = cx.colours();
    let label = title.clone().unwrap_or_else(|| body.clone());
    let title = title.map(|title| div().font_weight(FontWeight::BOLD).child(text(title)));
    let warning = div()
        .id("key-warning")
        .role(Role::Alert)
        .aria_label(label)
        .aria_description(body.clone())
        .p(px(16.))
        .border_1()
        .border_color(colour(colours.danger))
        .rounded(px(RADIUS_MD))
        .bg(colour(colours.bg_elevated))
        .text_color(colour(colours.fg))
        .children(title)
        .child(div().my(px(8.)).text_color(colour(colours.fg_muted)).child(text(body)))
        .children(more);
    div().flex_none().m(px(16.)).child(warning.named("key-warning"))
}
