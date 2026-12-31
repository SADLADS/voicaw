//! Searching a chat or a guild (`MessageSearch.jsx`, `ChatSearch.jsx`, `GuildSearch.jsx`): the box in the header, what's offered
//! while typing in it, and what was found. In a chat it's this device that looks, as nobody else can read it.

use std::rc::Rc;
use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc::unbounded;
use gpui::{
    Anchor, AnyElement, App, ClickEvent, Context, Deferred, Div, Entity, EventEmitter, Focusable,
    FontWeight, KeyDownEvent, MouseButton, Render, Role, ScrollHandle, SharedString, Stateful,
    Task, Window, anchored, deferred, div, point, prelude::*, px, relative, size,
};
use jiff::{ToSpan, civil::Date, tz::TimeZone};
use voicaw_client::chat::{Chats, Hits, InGuild, Message, Trouble, Wanted};
use voicaw_client::dates::Moment;
use voicaw_client::editor::{Content, Field};
use voicaw_client::pages::Route;
use voicaw_client::problem::Problem;
use voicaw_client::search_box::{Filter, Item, Offered, Within, has_values, offer, read};

use super::around::Between;
use super::days::{Picks, days};
use super::panel::{
    Alone, Place, alone, failed, head, jump, message, note, nothing, panel, small, small_button,
    title,
};
use crate::assets::icon;
use crate::avatar::avatar;
use crate::known::Known;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::messages::{MessageAlone, OpenChat, Told};
use crate::named::Named;
use crate::pages::go_to_message;
use crate::scroll::{Bar, scrolls, show_row};
use crate::suggestions::{SIDE, note as beside, title_of};
use crate::ui::{TEXT, colour, falls, icon, placed, text};
use crate::when::today;

const WIDTH: f32 = 220.;
const HEIGHT: f32 = 28.;
const OFFERS: f32 = 300.;
/// A channel's sign, and what's said of a message's.
const SMALL: f32 = 12.;
/// How many are shown, and how many more each time.
const PAGE: usize = 25;

/// Where it looks.
pub enum Of {
    Chat(Entity<OpenChat>),
    Guild(i64, Chats),
}

pub struct Finder {
    of: Of,
    known: Rc<Between>,
    field: Entity<MessageBox>,
    /// While the keyboard's in the field.
    offered: Option<Offered>,
    /// The one that Tab picks.
    at: usize,
    /// What was typed when the calendar was put at this day.
    day: Option<(String, Date)>,
    search: Option<Search>,
    trouble: Option<SharedString>,
    offers_scroll: ScrollHandle,
    /// Where the box is, and what's under it.
    place: Place,
    panel_at: Place,
    offers_at: Place,
}

struct Search {
    wanted: Wanted,
    newest_first: bool,
    /// None until it's done.
    found: Option<Found>,
    /// How many messages the server had to give for it so far.
    read: usize,
    scroll: ScrollHandle,
    /// Dropped, it stops.
    looking: Option<Task<()>>,
}

struct Found {
    count: usize,
    /// Each with its channel, in a guild.
    first: Vec<(Option<i64>, Alone)>,
    /// How many more there were that aren't for everybody to see.
    hidden: usize,
}

impl Found {
    fn have(&self) -> usize {
        self.first.len() + self.hidden
    }
}

struct Came {
    count: usize,
    first: Vec<(Option<i64>, Message)>,
}

impl From<Hits> for Came {
    fn from(Hits { count, first }: Hits) -> Self {
        Self { count, first: first.iter().map(|one| (None, Message::found(one))).collect() }
    }
}

impl From<InGuild> for Came {
    fn from(InGuild { count, messages }: InGuild) -> Self {
        let first = messages.into_iter().map(|(channel, one)| (Some(channel), one)).collect();
        Self { count, first }
    }
}

/// What's pressed in what was found.
impl EventEmitter<Told> for Finder {}

impl Of {
    /// What the box is called, and what's in it while it's empty.
    fn words(&self, name: &str, cx: &App) -> (SharedString, SharedString) {
        let says = cx.t_with("chat.search.placeholder", &[("name", &name)]);
        match self {
            Self::Chat(_) => (says.clone(), says),
            Self::Guild(..) => (cx.t("guilds.search.label"), says),
        }
    }
}

impl Finder {
    pub fn new(
        of: Of,
        known: Rc<Between>,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (label, says) = of.words(name, cx);
        let field = cx.new(|cx| {
            let mut field = MessageBox::field(Field::Line, "", None, label, says, window, cx);
            field.set_text(px(14.), px(21.));
            field.set_padding(size(px(8.), px(3.5)));
            field
        });
        cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            BoxEvent::Changed { edited } => {
                if *edited {
                    this.go_to(0, cx);
                }
                this.look(window, cx);
            }
            BoxEvent::Submitted => this.submit(window, cx),
            BoxEvent::Files(_) => {}
        })
        .detach();
        let focus = field.focus_handle(cx);
        cx.on_focus(&focus, window, Self::look).detach();
        cx.on_blur(&focus, window, Self::look).detach();
        Self {
            of,
            known,
            field,
            offered: None,
            at: 0,
            day: None,
            search: None,
            trouble: None,
            offers_scroll: ScrollHandle::new(),
            place: Place::default(),
            panel_at: Place::default(),
            offers_at: Place::default(),
        }
    }

    /// Somebody's called something else, or looks different.
    pub fn faces_changed(&mut self, name: &str, cx: &mut Context<Self>) {
        let (label, says) = self.of.words(name, cx);
        self.field.update(cx, |field, cx| field.rename(label, says, cx));
        let found = self.search.iter().filter_map(|it| it.found.as_ref());
        for (_, (_, said)) in found.flat_map(|found| &found.first) {
            said.update(cx, MessageAlone::faces_changed);
        }
        cx.notify();
    }

    fn is_guild(&self) -> bool {
        matches!(self.of, Of::Guild(..))
    }

    fn within(&self) -> Within {
        let channels = self.is_guild().then(|| self.known.written_in());
        Within { people: self.known.mentionable().people, channels }
    }

    // ---- what's offered

    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_it = self.field.focus_handle(cx).is_focused(window);
        let field = self.field.read(cx);
        let before = has_it.then_some(field.editor().before_cursor());
        let offered = before.and_then(|before| offer(before, self.is_guild(), || self.within()));
        if let Some(Offered { filter: Some(filter), value, .. }) = &offered
            && filter.is_day()
            && self.day.as_ref().is_none_or(|(typed, _)| typed != value)
        {
            // Until it's a day, it stays where it was.
            let day = cx.dates().parse(value).or(self.day.as_ref().map(|(_, day)| *day));
            self.day = Some((value.clone(), day.unwrap_or_else(today)));
        }
        self.offered = offered;
        cx.notify();
    }

    fn go_to(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.at != at {
            self.at = at;
            cx.notify();
        }
    }

    /// Which day the calendar's at, and for what.
    fn calendar(&self) -> Option<(Filter, Date)> {
        let filter = self.offered.as_ref()?.filter.filter(|it| it.is_day())?;
        Some((filter, self.day.as_ref()?.1))
    }

    fn move_to(&mut self, day: Date, cx: &mut Context<Self>) {
        if let Some((_, at)) = &mut self.day {
            *at = day;
            cx.notify();
        }
    }

    fn write(&mut self, written: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(long) = self.offered.as_ref().map(|it| it.typed.len()) else { return };
        self.field.update(cx, |field, cx| {
            field.edit(window, cx, |editor| {
                editor.end_step();
                editor.complete(long, &Content::plain(written));
            });
        });
    }

    fn pick(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let written = self.offered.as_ref().and_then(|it| it.written(at));
        if let Some(written) = written {
            self.write(&written, window, cx);
        }
    }

    fn pick_day(&mut self, day: Date, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((filter, _)) = self.calendar() {
            self.write(&filter.with_day(day, &cx.dates()), window, cx);
        }
    }

    /// Whether it was for this, and not for the field.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let held = event.keystroke.modifiers;
        if held.control || held.alt || held.platform {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if let Some((_, day)) = self.calendar() {
            return self.calendar_key(key, day, window, cx);
        }
        let offered = self.offered.as_ref().filter(|it| !it.items.is_empty());
        let Some(offered) = offered else {
            if key == "escape" {
                self.close(cx);
            }
            return key == "escape";
        };
        let many = offered.items.len();
        let at = self.at.min(many - 1);
        match key {
            "down" | "up" => {
                self.go_to((at + if key == "down" { 1 } else { many - 1 }) % many, cx);
                // After what they are.
                show_row(&self.offers_scroll, self.at + 1);
            }
            "tab" => self.pick(at, window, cx),
            // Else it searches: what's offered is already there, or nothing was begun.
            "enter"
                if offered.filter.is_some()
                    && !offered.value.is_empty()
                    && !offered.is_typed(at) =>
            {
                self.pick(at, window, cx);
            }
            "escape" => window.blur(cx),
            _ => return false,
        }
        true
    }

    fn calendar_key(
        &mut self,
        key: &str,
        day: Date,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let value = self.offered.as_ref().map(|it| it.value.clone()).unwrap_or_default();
        let typed = cx.dates().parse(&value);
        match key {
            "up" => self.move_to(day.saturating_sub(1.week()), cx),
            "down" => self.move_to(day.saturating_add(1.week()), cx),
            // In what's typed, they move the cursor.
            "left" if value.is_empty() => self.move_to(day.saturating_sub(1.day()), cx),
            "right" if value.is_empty() => self.move_to(day.saturating_add(1.day()), cx),
            "tab" => self.pick_day(day, window, cx),
            // Else it searches, or says that it isn't a day.
            "enter" if value.is_empty() || typed.is_some_and(|typed| typed != day) => {
                self.pick_day(day, window, cx);
            }
            "escape" => window.blur(cx),
            _ => return false,
        }
        true
    }

    // ---- searching

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.field.read(cx).editor().text().to_owned();
        let (dates, zone) = (cx.dates(), TimeZone::system());
        let read = read(&query, &self.within(), &dates, cx.language(), today(), &zone);
        if read.is_empty() {
            return;
        }
        window.blur(cx);
        if read.problems.is_empty() {
            let newest_first = self.search.as_ref().is_none_or(|it| it.newest_first);
            self.start(read.wanted, newest_first, cx);
        } else {
            self.search = None;
            self.trouble = Some(read.problems.join(". ").into());
            cx.notify();
        }
    }

    fn start(&mut self, wanted: Wanted, newest_first: bool, cx: &mut Context<Self>) {
        self.trouble = None;
        let scroll = ScrollHandle::new();
        self.search =
            Some(Search { wanted, newest_first, found: None, read: 0, scroll, looking: None });
        self.go_on(cx);
    }

    /// Looks for the first ones, or for more.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        let Some(search) = &mut self.search else { return };
        let have = search.found.as_ref().map(Found::have);
        let (wanted, newest_first) = (search.wanted.clone(), search.newest_first);
        let chat = match &self.of {
            Of::Chat(messages) => messages.read(cx).chat().clone(),
            Of::Guild(guild, chats) => {
                let (guild, chats) = (*guild, chats.clone());
                search.looking = Some(cx.spawn(async move |this, cx| {
                    let after = have.unwrap_or(0);
                    let found = chats.search_guild(guild, &wanted, newest_first, after).await;
                    let _ = this.update(cx, |this, cx| this.came(found.map(Came::from), cx));
                }));
                return cx.notify();
            }
        };
        search.looking = Some(cx.spawn(async move |this, cx| {
            let (tell, mut told) = unbounded();
            let progress = move |read| drop(tell.unbounded_send(read));
            let limit = have.unwrap_or(0) + PAGE;
            let hits = chat.search(wanted, limit, newest_first, have.is_some(), progress);
            let tells = async {
                while let Some(read) = told.next().await {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(search) = &mut this.search {
                            search.read = read;
                            cx.notify();
                        }
                    });
                }
            };
            // It has told everything once it's done.
            let (hits, ()) = futures::join!(hits, tells);
            let _ = this.update(cx, |this, cx| this.came(hits.map(Came::from), cx));
        }));
        cx.notify();
    }

    fn came(&mut self, came: Result<Came, Trouble>, cx: &mut Context<Self>) {
        let Some(search) = &mut self.search else { return };
        search.looking = None;
        match came {
            Ok(Came { count, first }) => {
                let none = Found { count, first: Vec::new(), hidden: 0 };
                let mut found = search.found.take().unwrap_or(none);
                found.count = count;
                for (channel, one) in first {
                    // Until they've said that they may see it, which is asked where it's from.
                    if channel.is_some_and(|channel| self.known.is_nsfw(channel)) {
                        found.hidden += 1;
                    } else if !found.first.iter().any(|(_, (it, _))| it.id == one.id) {
                        found.first.push((channel, alone(Arc::new(one), &self.known, cx)));
                    }
                }
                search.found = Some(found);
            }
            Err(why) => self.trouble = Some(Problem::chat(&why, cx.language()).text.into()),
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        (self.search, self.trouble) = (None, None);
        cx.notify();
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(cx);
        self.field.update(cx, MessageBox::clear);
        window.focus(&self.field.focus_handle(cx), cx);
        self.at = 0;
        self.look(window, cx);
    }

    // ---- drawing

    /// What's in a row.
    fn inside(&self, item: &Item, cx: &App) -> Vec<AnyElement> {
        let muted = colour(cx.colours().fg_muted);
        let name = |name: &str| div().min_w_0().truncate().child(text(name.to_owned()));
        match item {
            Item::Filter(filter) => {
                let hint = match filter {
                    Filter::From | Filter::Mentions => cx.t("guilds.search.hint.user"),
                    Filter::In => cx.t("guilds.search.hint.channel"),
                    Filter::Has => {
                        let all = has_values(self.is_guild());
                        let mut all: Vec<_> = all.iter().map(|(name, _)| *name).collect();
                        let last = all.pop().unwrap_or_default();
                        let values = all.join(", ");
                        cx.t_with("guilds.search.hint.has", &[("values", &values), ("last", &last)])
                    }
                    Filter::Before | Filter::After => {
                        let example = cx.dates().date(Moment::on(today()));
                        cx.t_with("guilds.search.hint.date", &[("example", &example)])
                    }
                };
                let word = name(&format!("{}:", filter.name())).flex_none();
                let word = word.font_weight(FontWeight::BLACK);
                vec![word.into_any_element(), beside(&hint, muted).into_any_element()]
            }
            Item::Has(value) => vec![name(value).into_any_element()],
            Item::Channel(called) => {
                let sign = icon(icon::HASHTAG).size(px(SMALL * icon::wide(icon::HASHTAG)));
                let sign = sign.flex_none().text_color(muted);
                vec![sign.into_any_element(), name(called).into_any_element()]
            }
            Item::Person(one) => {
                let shown = self.known.picture(&one.id.to_string());
                let shown = avatar(one.id, one.username.clone(), shown, SIDE);
                let mut all = vec![
                    div().flex_none().child(shown).into_any_element(),
                    name(&one.name).into_any_element(),
                ];
                if one.username != one.name {
                    all.push(beside(&one.username, muted).into_any_element());
                }
                all
            }
        }
    }

    fn row(&self, index: usize, item: &Item, is_at: bool, cx: &Context<Self>) -> AnyElement {
        div()
            .id(("offer", index))
            .role(Role::ListBoxOption)
            .aria_selected(is_at)
            .min_h(px(30.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(6.))
            .py(px(3.))
            .rounded(px(4.))
            .when(is_at, |it| it.bg(colour(cx.colours().bg_elevated_hover)))
            .cursor_pointer()
            .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                if *is_over {
                    this.go_to(index, cx);
                }
            }))
            // Whoever types goes on.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.pick(index, window, cx);
                }),
            )
            .children(self.inside(item, cx))
            .named_as(|| format!("offer {index}"))
            .into_any_element()
    }

    fn offers(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Deferred> {
        let offered = self.offered.as_ref()?;
        let inside = if let Some((filter, day)) = self.calendar() {
            let key = match filter {
                Filter::Before => "guilds.search.datePicker.before",
                _ => "guilds.search.datePicker.after",
            };
            let this = cx.weak_entity();
            let moves: Picks = Rc::new(move |day, _, cx| {
                let _ = this.update(cx, |this, cx| this.move_to(day, cx));
            });
            let this = cx.weak_entity();
            let picks: Picks = Rc::new(move |day, window, cx| {
                let _ = this.update(cx, |this, cx| this.pick_day(day, window, cx));
            });
            days(cx.t(key), day, &moves, &picks, cx).into_any_element()
        } else if offered.items.is_empty() {
            return None;
        } else {
            let options = cx.t("guilds.search.options");
            let title = match offered.filter {
                None => options.clone(),
                Some(Filter::Has) => cx.t("guilds.search.messageContains"),
                Some(Filter::In) => cx.t("guilds.search.channels"),
                Some(_) => cx.t("common.members"),
            };
            let at = self.at.min(offered.items.len() - 1);
            let rows = offered.items.iter().enumerate();
            let rows: Vec<_> =
                rows.map(|(index, item)| self.row(index, item, index == at, cx)).collect();
            let rows = div()
                .id("offered")
                .role(Role::ListBox)
                .aria_label(options)
                .p(px(4.))
                .child(title_of(text(title).into_any_element(), cx))
                .children(rows);
            let rows = scrolls("offers", &self.offers_scroll, Bar::Page, rows, window, cx);
            // Without its edges.
            rows.max_h(px(358.)).into_any_element()
        };
        let colours = cx.colours();
        let over = div()
            .occlude()
            .w(px(OFFERS))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(8.))
            .bg(colour(colours.bg_elevated))
            .shadow(vec![falls(colours.shadow, 8., 24.)])
            .text_color(colour(colours.fg))
            .text_size(px(TEXT))
            .map(|it| match self.is_guild() {
                true => it.line_height(relative(1.5)).font_weight(FontWeight::NORMAL),
                // As the header it's under.
                false => it.line_height(relative(1.2)).font_weight(FontWeight::SEMIBOLD),
            })
            .child(placed(&self.offers_at))
            .child(inside)
            .named("search-offers");
        let under = anchored()
            .attach(self.place.get(), Anchor::BottomRight)
            .anchor(Anchor::TopRight)
            .offset(point(px(0.), px(6.)))
            .snap_to_window_with_margin(px(8.));
        // Over what was found.
        Some(deferred(under.child(over)).with_priority(2))
    }

    /// The box's cross, or what it's for.
    fn sign(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let front = colour(colours.fg_muted);
        let sign = |path| icon(path).size(px(13.)).text_color(front);
        let place = div()
            .id("search-sign")
            .flex_none()
            .size(px(HEIGHT))
            .flex()
            .items_center()
            .justify_center();
        if self.field.read(cx).editor().text().is_empty() {
            return place.child(sign(icon::MAGNIFYING_GLASS));
        }
        let under = colour(colours.fg);
        place
            .group("clear-search")
            .role(Role::Button)
            .aria_label(cx.t("guilds.search.clear"))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx)))
            .child(sign(icon::XMARK).group_hover("clear-search", move |it| it.text_color(under)))
            .named("clear-search")
    }

    fn order(&self, search: &Search, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut one = |id, key, newest_first: bool| {
            let is_on = search.newest_first == newest_first;
            let colours = cx.colours();
            let front = colour(if is_on { colours.fg } else { colours.fg_muted });
            let press = cx.listener(move |this, _: &ClickEvent, _, cx| {
                let wanted = this.search.as_ref().map(|it| it.wanted.clone());
                if let Some(wanted) = wanted {
                    this.start(wanted, newest_first, cx);
                }
            });
            small_button(id, cx.t(key), press, window, cx)
                .aria_selected(is_on)
                .border_color(if is_on { front } else { gpui::transparent_black() })
                .text_color(front)
                .when(is_on, |it| it.bg(colour(colours.bg_hover)))
                .named(id)
        };
        let newest = one("newest", "guilds.search.newest", true);
        let oldest = one("oldest", "guilds.search.oldest", false);
        let both = div()
            .id("sort")
            .role(Role::Group)
            .aria_label(cx.t("guilds.search.sort"))
            .ml_auto()
            .flex()
            .gap(px(4.))
            .child(newest)
            .child(oldest);
        div().flex_none().flex().px(px(12.)).pt(px(6.)).child(both)
    }

    /// Which channel a message was found in.
    fn whence(&self, channel: i64, cx: &App) -> AnyElement {
        let muted = colour(cx.colours().fg_muted);
        let name = self.known.name_of(channel).map(SharedString::from);
        let name = name.unwrap_or_else(|| cx.t("guilds.search.unknownChannel"));
        div()
            .mb(px(4.))
            .flex()
            .items_center()
            .gap(px(3.))
            .text_size(px(SMALL))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted)
            .child(
                icon(icon::HASHTAG).size(px(SMALL * icon::wide(icon::HASHTAG))).text_color(muted),
            )
            .child(div().min_w_0().truncate().child(text(name)))
            .into_any_element()
    }

    fn results(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut inside = Vec::new();
        if let Some(why) = &self.trouble {
            inside.push(failed(why, cx).into_any_element());
        }
        let Some(search) = &self.search else { return inside };
        if let Some(found) = &search.found {
            if found.have() == 0 {
                let (none, how) = ("guilds.search.noResults", "guilds.search.noResultsHint");
                let none = nothing("no-results", cx.t(none), cx.t(how), cx);
                inside.push(none.into_any_element());
            }
            if found.hidden > 0 {
                let words = cx.t_count("guilds.search.nsfwHidden", found.hidden as u64, &[]);
                inside.push(note(words, cx).named("hidden-results").into_any_element());
            }
            for (channel, (one, said)) in &found.first {
                let Some(id) = one.id.stored() else { continue };
                let channel = *channel;
                let to = cx.listener(move |this, _: &ClickEvent, _, cx| match &this.of {
                    Of::Chat(messages) => messages.update(cx, |chat, cx| chat.find(id, cx)),
                    Of::Guild(guild, _) => {
                        let way =
                            |channel| this.known.guilds.borrow().way_to_messages(*guild, channel);
                        go_to_message(channel.map_or(Route::guild(*guild, None), way), id, cx);
                    }
                });
                let from = channel.map(|channel| self.whence(channel, cx));
                // Each has its own of what's drawn in it.
                let to = window.with_id(("found", id as u64), |window| {
                    jump(to, window, cx).named_as(|| format!("jump {id}"))
                });
                inside.push(message(one, said, (from, to), &self.known, cx).into_any_element());
            }
        }
        if search.looking.is_some() {
            let words = match search.read {
                0 => cx.t("guilds.search.searching"),
                read => cx.t_count("chat.search.reading", read as u64, &[]),
            };
            inside.push(note(words, cx).into_any_element());
        } else if search.found.as_ref().is_some_and(|it| it.have() < it.count) {
            let press = cx.listener(|this, _: &ClickEvent, _, cx| {
                if let Some(search) = &mut this.search {
                    search.read = 0;
                }
                this.go_on(cx);
            });
            let more =
                small_button("more-results", cx.t("guilds.search.loadMore"), press, window, cx);
            let more = more.border_color(gpui::transparent_black()).named("more-results");
            let row = div().flex().justify_center().mt(px(4.)).mb(px(8.)).child(more);
            inside.push(row.into_any_element());
        }
        inside
    }

    fn panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.search.is_none() && self.trouble.is_none() {
            return None;
        }
        let found = self.search.as_ref().and_then(|it| it.found.as_ref());
        let words = match found {
            Some(found) => cx.t_count("guilds.search.resultCount", found.count as u64, &[]),
            None => cx.t("common.search"),
        };
        let close = cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx));
        let close = small("close-results", cx.t("common.close"), close, window, cx);
        let top = head(cx).child(title(words)).child(close.named("close-results"));
        let order = self.search.as_ref().map(|search| self.order(search, window, cx));
        let top = div().flex_none().child(top).children(order).into_any_element();
        let inside = self.results(window, cx);
        let scroll = self.search.as_ref().map(|it| it.scroll.clone()).unwrap_or_default();
        let (this, offers) = (cx.weak_entity(), self.offers_at.clone());
        let close = Rc::new(move |window: &mut Window, cx: &mut App| {
            // What's offered is over it, and part of the box.
            if !offers.get().contains(&window.mouse_position()) {
                let _ = this.update(cx, |this, cx| this.close(cx));
            }
        });
        let label = cx.t("guilds.search.results");
        let at = (&self.panel_at, &self.place);
        Some(panel(("results", label), at, (top, inside), &scroll, close, window, cx))
    }
}

impl Render for Finder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let offers = self.offers(window, cx);
        if offers.is_none() {
            self.offers_at.take();
        }
        let panel = self.panel(window, cx);
        let colours = cx.colours();
        div()
            .relative()
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .flex()
            .rounded(px(4.))
            .bg(colour(colours.bg_base))
            .font_weight(FontWeight::NORMAL)
            .child(placed(&self.place))
            // Before the field hears it.
            .capture_key_down(cx.listener(|this, event, window, cx| {
                if this.key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(div().flex_1().min_w_0().child(self.field.clone()).named("search-box"))
            .child(self.sign(cx))
            .children(offers)
            .children(panel)
    }
}
