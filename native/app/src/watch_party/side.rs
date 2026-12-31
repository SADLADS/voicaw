//! What's beside the player: adding to it, what's on and what comes next, and what was done.

use std::collections::HashSet;

use gpui::{
    App, ClickEvent, Context, Div, ElementId, Entity, EventEmitter, FontWeight, MouseButton,
    Render, Role, ScrollHandle, SharedString, Stateful, Task, Window, div, prelude::*, px,
    relative, size,
};
use voicaw_client::dates::Moment;
use voicaw_client::editor::Field;
use voicaw_client::permissions::Permissions;
use voicaw_client::server::Failure;
use voicaw_client::watch_party::{
    Did, Entry, Item, MediaServer, Party, Place, Typed, Video, add, clock,
};

use super::WatchParty;
use super::panel::title;
use super::player::tool;
use super::queue::Dragged;
use super::search::Search;
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::home::Home;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::ui::{colour, icon, text};
use crate::voice::tabular;

/// It's to go, which it only can while nothing's on.
pub struct Closed;

pub struct Side {
    pub(super) watch: Entity<WatchParty>,
    pub(super) home: Entity<Home>,
    pub(super) place: Place,
    /// A link, or what's searched for.
    field: Entity<MessageBox>,
    /// Words are searched for on YouTube, though the guild has a server of its own.
    wants_youtube: bool,
    /// The link that's being added.
    adding_link: Option<Task<()>>,
    pub(super) trouble: Option<SharedString>,
    pub(super) search: Option<Search>,
    /// Videos that were added from what was found.
    pub(super) added: HashSet<Video>,
    pub(super) adding: Option<Video>,
    pub(super) dragged: Dragged,
    shows_log: bool,
    scrolled: ScrollHandle,
}

impl EventEmitter<Closed> for Side {}

impl Side {
    pub fn new(
        watch: Entity<WatchParty>,
        home: Entity<Home>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&watch, |this, _, cx| {
            this.settle(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&home, |this, _, cx| {
            this.name_field(cx);
            cx.notify();
        })
        .detach();
        let hint = cx.t("voice.watchParty.linkPlaceholder");
        let field = cx.new(|cx| {
            let label = hint.clone();
            let mut it = MessageBox::field(Field::Line, "", None, label, hint, window, cx);
            it.set_padding(size(px(10.), px(6.)));
            it
        });
        cx.subscribe(&field, |this, _, event, cx| {
            if matches!(event, BoxEvent::Submitted) {
                this.submit(cx);
            }
            cx.notify();
        })
        .detach();
        let mut this = Self {
            watch,
            home,
            place,
            field,
            wants_youtube: false,
            adding_link: None,
            trouble: None,
            search: None,
            added: HashSet::new(),
            adding: None,
            dragged: Dragged::default(),
            shows_log: false,
            scrolled: ScrollHandle::new(),
        };
        this.name_field(cx);
        this
    }

    /// The guild's own, if it has one.
    pub(super) fn media_server(&self, cx: &App) -> Option<MediaServer> {
        let home = self.home.read(cx);
        home.guilds().layout(self.place.0)?.media_server.clone()
    }

    /// Words are searched for there, not on YouTube.
    pub(super) fn searches_media(&self, cx: &App) -> bool {
        !self.wants_youtube && self.media_server(cx).is_some()
    }

    /// Says where it searches.
    fn name_field(&mut self, cx: &mut Context<Self>) {
        let server = self.media_server(cx).filter(|_| !self.wants_youtube);
        let hint = match server {
            Some(server) => {
                cx.t_with("voice.watchParty.media.placeholder", &[("server", &server.name)])
            }
            None => cx.t("voice.watchParty.linkPlaceholder"),
        };
        self.field.update(cx, |field, cx| field.rename(hint.clone(), hint, cx));
    }

    pub(super) fn party<'a>(&self, cx: &'a App) -> Option<&'a Party> {
        self.watch.read(cx).party(self.place.1)
    }

    /// What we may do in the channel.
    pub(super) fn may(&self, cx: &App) -> Permissions {
        let home = self.home.read(cx);
        let guilds = home.guilds();
        let channel = guilds.layout(self.place.0).and_then(|it| it.channel(self.place.1));
        channel.map_or_else(Permissions::default, |channel| channel.my_permissions)
    }

    pub(super) fn failed(&mut self, failure: &Failure, cx: &mut Context<Self>) {
        let instead = cx.t("voice.watchParty.failed");
        self.trouble = Some(failure.text(cx.language(), Some(&*instead)).into());
        cx.notify();
    }

    /// A link is added; words are searched for.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let written = self.field.read(cx).editor().text().to_owned();
        if self.adding_link.is_some() {
            return;
        }
        let server = self.media_server(cx);
        let video = match Typed::read(&written, server.as_ref()) {
            Typed::Nothing => return,
            Typed::Words => {
                self.trouble = None;
                return self.look_for(written.trim().to_owned(), cx);
            }
            Typed::Link => {
                self.trouble = Some(match &server {
                    Some(server) => {
                        cx.t_with("voice.watchParty.media.notAVideo", &[("server", &server.name)])
                    }
                    None => cx.t("voice.watchParty.notAVideo"),
                });
                return cx.notify();
            }
            Typed::Video(video) => video,
        };
        self.trouble = None;
        let place = self.place;
        let done = self.watch.update(cx, |watch, cx| {
            watch.change(place, cx, async move |server| add(&server, place, &video).await)
        });
        self.adding_link = Some(cx.spawn(async move |this, cx| {
            let done = done.await;
            // Fails when the page was closed.
            let _ = this.update(cx, |this, cx| {
                this.adding_link = None;
                match done {
                    // Unless something else was typed meanwhile.
                    Ok(()) if this.field.read(cx).editor().text() == written => {
                        this.field.update(cx, MessageBox::empty);
                    }
                    Ok(()) => {}
                    Err(failure) => this.failed(&failure, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    // ---- drawing

    fn head(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let says = cx.t("voice.watchParty.closePanel");
        let close = ("close-party", icon::XMARK, colour(cx.colours().fg));
        let close = self.party(cx).is_none().then(|| {
            let closes = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Closed));
            tool(close, says, None, window, cx).on_click(closes)
        });
        let words = div()
            .text_size(px(16.))
            .line_height(relative(1.2))
            .font_weight(FontWeight::BOLD)
            .child(text(cx.t("voice.watchParty.title")));
        div().flex_none().flex().items_center().justify_between().child(words).children(close)
    }

    /// Where words are searched for, if the guild has a server of its own.
    fn sources(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let server = self.media_server(cx)?;
        let colours = cx.colours();
        let (muted, front) = (colour(colours.fg_muted), colour(colours.fg));
        let (behind, over) = (colour(colours.bg_subtle), colour(colours.bg_hover));
        let youtube = cx.t("voice.watchParty.media.youtube");
        let one = |(id, words, is_youtube): (&'static str, SharedString, bool)| {
            let is_on = self.wants_youtube == is_youtube;
            let focus = own_focus(id.into(), window, cx).tab_stop(true);
            div()
                .id(id)
                .named(id)
                .role(Role::Button)
                .aria_label(words.clone())
                .aria_toggled(is_on.into())
                .track_focus(&focus)
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .relative()
                .flex_1()
                .min_w_0()
                .px(px(10.))
                .py(px(4.))
                .rounded(px(6.))
                .cursor_pointer()
                .text_center()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if is_on { front } else { muted })
                .when(is_on, |it| it.bg(over))
                .hover(|it| it.text_color(front))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.wants_youtube = is_youtube;
                    this.name_field(cx);
                    cx.notify();
                }))
                .child(div().truncate().child(text(words)))
                .children(ring(&focus, 6., 0., window, cx))
        };
        let both = [("from-media", server.name.into(), false), ("from-youtube", youtube, true)];
        let both = both.map(one);
        Some(
            div()
                .id("party-sources")
                .named("party-sources")
                .role(Role::Group)
                .aria_label(cx.t("voice.watchParty.media.searchWhere"))
                .flex_none()
                .flex()
                .gap(px(4.))
                .p(px(3.))
                .rounded(px(8.))
                .bg(behind)
                .children(both),
        )
    }

    fn add_box(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let (line, behind) = (colour(colours.border_light), colour(colours.bg_base));
        let server = self.media_server(cx);
        let typed = Typed::read(self.field.read(cx).editor().text(), server.as_ref());
        let words = match typed {
            Typed::Words => "voice.watchParty.search.submit",
            _ if self.party(cx).is_some() => "voice.watchParty.addToQueue",
            _ => "voice.watchParty.play",
        };
        let is_disabled = typed == Typed::Nothing || self.adding_link.is_some();
        let words = cx.t(words);
        let press = cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx));
        let button = pressable("party-add", words.clone(), words, true, window, cx);
        let button = match is_disabled {
            true => button.opacity(0.6),
            false => button.cursor_pointer().on_click(press),
        };
        let field = div()
            .named("party-box")
            .flex_1()
            .min_w_0()
            .border_1()
            .border_color(line)
            .rounded(px(6.))
            .bg(behind)
            .child(self.field.clone());
        div().flex_none().flex().gap(px(6.)).child(field).child(button)
    }

    /// What was done: the last of it, or all once it's pressed.
    fn done(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let all: Vec<_> = self.watch.read(cx).log(self.place.1)?.newest_first().cloned().collect();
        let latest = all.first()?;
        let colours = cx.colours();
        let (muted, front) = (colour(colours.fg_muted), colour(colours.fg));
        let is_open = self.shows_log;
        let arrow = if is_open { icon::CHEVRON_DOWN } else { icon::CHEVRON_RIGHT };
        let count = all.len() as u64;
        let words = cx.t_count("voice.watchParty.activity.title", count, &[]);
        let focus = own_focus("party-log".into(), window, cx).tab_stop(true);
        let arrow = icon(arrow).size(px(16.)).text_color(muted);
        let latest = (!is_open).then(|| {
            let latest = text(describe(latest, &self.home, cx));
            div().flex_1().min_w_0().truncate().text_size(px(12.8)).child(latest)
        });
        let head = div()
            .id("party-log")
            .named("party-log")
            .role(Role::Button)
            .aria_expanded(is_open)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .py(px(4.))
            .cursor_pointer()
            .text_color(muted)
            .hover(|it| it.text_color(front))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.shows_log = !this.shows_log;
                cx.notify();
            }))
            .child(div().w(px(20.)).flex_none().flex().justify_center().child(arrow))
            .child(label(words, cx).flex_none())
            .children(latest)
            .children(ring(&focus, 6., 0., window, cx));
        let dates = cx.dates();
        let row = |entry: &Entry| {
            let at = dates.time_with_seconds(Moment::here(entry.at));
            let at = div()
                .flex_none()
                .text_size(px(12.))
                .line_height(px(21.4))
                .text_color(muted)
                .child(text(at));
            let what = text(describe(entry, &self.home, cx));
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .px(px(4.))
                .py(px(2.))
                .text_size(px(13.6))
                .child(div().flex_1().min_w_0().child(what))
                .child(at.font_features(tabular()))
        };
        let list = is_open.then(|| {
            let list = div().named("party-done").flex().flex_col().gap(px(2.));
            list.children(all.iter().map(row))
        });
        Some(div().flex_none().flex().flex_col().gap(px(4.)).pb(px(8.)).child(head).children(list))
    }
}

impl Render for Side {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let may_add = self.may(cx).has(Permissions::QUEUE_VIDEOS);
        let danger = colour(cx.colours().danger_text);
        let trouble = self.trouble.clone().map(|words| {
            let it = div().id("party-trouble").named("party-trouble").role(Role::Alert);
            it.flex_none().text_color(danger).child(text(words))
        });
        let party = self.party(cx).cloned();
        let side = div()
            .id("party-side")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(self.head(window, cx))
            .children(if may_add { self.sources(window, cx) } else { None })
            .children(may_add.then(|| self.add_box(window, cx)))
            .children(trouble)
            .children(if may_add { self.results(window, cx) } else { None })
            .children(party.as_ref().map(|party| now_watching(party, &self.home, cx)))
            .children(party.as_ref().map(|party| self.queue(&party.queue, window, cx)))
            .children(self.done(window, cx));
        scrolls("party-side", &self.scrolled, Bar::Page, side, window, cx)
            .size_full()
            .named("party-side")
    }
}

/// Above something.
pub(super) fn label(words: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words.into().to_uppercase()))
}

pub(super) fn note(words: SharedString, cx: &App) -> Div {
    div().flex_none().text_color(colour(cx.colours().fg_muted)).child(text(words))
}

pub(super) fn added_by(item: &Item, home: &Entity<Home>, cx: &App) -> Option<String> {
    let name = home.read(cx).directory().name(item.added_by?).to_owned();
    Some(cx.t_with("voice.watchParty.addedBy", &[("name", &name)]).to_string())
}

/// A button, the main one or a quieter one. `says`: what it's called, if that's more than `words`. The box beside it
/// keeps the keyboard.
pub(super) fn pressable(
    id: impl Into<ElementId>,
    words: SharedString,
    says: SharedString,
    is_main: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let focus = own_focus(id.clone(), window, cx).tab_stop(true);
    let colours = cx.colours();
    let (front, behind, under) = match is_main {
        true => (colours.on_accent, colours.accent, colours.accent_hover),
        false => (colours.fg_muted, colours.bg_hover, colours.bg_hover),
    };
    let name = id.to_string();
    div()
        .id(id)
        .named_as(|| name)
        .role(Role::Button)
        .aria_label(says)
        .track_focus(&focus)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(14.))
        .py(px(6.))
        .rounded(px(6.))
        .bg(colour(behind))
        .hover(move |it| it.bg(colour(under)))
        .text_color(colour(front))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(text(words))
        .children(ring(&focus, 6., 0., window, cx))
}

/// As a sentence.
fn describe(entry: &Entry, home: &Entity<Home>, cx: &App) -> SharedString {
    let name = entry.user_id.map(|person| home.read(cx).directory().name(person).to_owned());
    let (name, title) = (name.unwrap_or_default(), title(entry.title.as_ref(), cx));
    let (from, to) = match entry.did {
        Did::Move { to } => (String::new(), to.to_string()),
        Did::Seek { from, to } => (clock(from), clock(to)),
        _ => Default::default(),
    };
    cx.t_with(entry.did.key(), &[("name", &name), ("title", &title), ("from", &from), ("to", &to)])
}

/// What's on now.
fn now_watching(party: &Party, home: &Entity<Home>, cx: &App) -> Stateful<Div> {
    let colours = cx.colours();
    let (muted, item) = (colour(colours.fg_muted), &party.current);
    let about = [item.about(cx.language()), item.duration.map(clock), added_by(item, home, cx)];
    let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    div()
        .id("party-now")
        .named("party-now")
        .flex_none()
        .px(px(10.))
        .py(px(8.))
        .rounded(px(6.))
        .bg(colour(colours.accent_soft))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(label(cx.t("voice.watchParty.nowPlaying"), cx))
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(text(title(item.title.as_ref(), cx))),
        )
        .child(div().truncate().text_size(px(12.8)).text_color(muted).child(text(about)))
}
