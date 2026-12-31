//! Choosing an emoji (`EmojiPicker.jsx`): those used most, then all of them by what they are, or what's searched for.
//! Only the ones that are seen are drawn.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, AvailableSpace, Bounds, ClickEvent,
    ContentMask, Context, Deferred, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point, Render, Role, ScrollHandle,
    SharedString, Stateful, Toggled, Window, anchored, canvas, deferred, div, point, prelude::*,
    px, size,
};
use voicaw_client::editor::Field;
use voicaw_client::emoji::{self, Added, KINDS, Used};
use voicaw_client::gifs::Gif;
use voicaw_client::guilds::Guild;
use voicaw_client::theme::{DURATION_BASE, RADIUS_LG};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::gif_picker::{Chosen, GifPicker, tab};
use crate::guild_icon;
use crate::known::Known;
use crate::look::Looks;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::messages::picture;
use crate::named::Named;
use crate::scroll::{Bar, Place, Reach, around, scrolls};
use crate::ui::{colour, ease_out, icon, lifted, text, tip, under_pointer};

pub const WIDTH: f32 = 360.;
/// With GIFs, so that two beside each other aren't tiny.
const WIDER: f32 = 420.;
const HIGHEST: f32 = 420.;
/// How high a row is, and the least that one of it is wide.
const SIDE: f32 = 36.;
const TITLE: f32 = 23.2;
/// Around them all: above, at the sides and below.
const AROUND: (f32, f32, f32) = (4., 8., 8.);
/// How many of those used most.
const MOST: usize = 16;
const FOUND: usize = 120;
/// Of guilds' own, which come first.
const FOUND_ADDED: usize = 60;
/// What the skin tones are shown on.
const HAND: &str = "hand";

/// As high as it is in this window.
pub fn height(window: &Window) -> Pixels {
    px(HIGHEST).min(window.viewport_size().height * 0.6)
}

/// One that's open over `at`, their right edges in line; or under it if there's no room.
pub fn beside(at: Bounds<Pixels>, picker: &Entity<EmojiPicker>, window: &Window) -> Deferred {
    let (room, high) = (window.viewport_size(), height(window));
    let right = at.right().max(px(WIDTH + 12.)).min(room.width - px(12.));
    let least = high + px(16.);
    let (corner, y) = if at.top() < least {
        (Anchor::TopRight, at.bottom().min(room.height - least) + px(8.))
    } else {
        (Anchor::BottomRight, at.top() - px(8.))
    };
    let placed = anchored().position(point(right, y)).anchor(corner).child(picker.clone());
    deferred(placed).with_priority(1)
}

pub enum Picked {
    /// This, as it's written in a message.
    Emoji(String),
    Gif(Gif),
    /// It's done with.
    Closed,
}

/// One that can be picked.
#[derive(Clone)]
enum One {
    Drawn(&'static emoji::Emoji),
    /// One of a guild's own.
    Added(Added),
}

impl One {
    /// As it's counted.
    fn of(id: &str, known: &dyn Known) -> Option<Self> {
        match id.strip_prefix("custom:") {
            Some(id) => known.guilds()?.emoji_by_id(id).map(Self::Added),
            None => emoji::by_id(id).map(Self::Drawn),
        }
    }

    fn written(&self, tone: u8) -> String {
        match self {
            Self::Drawn(one) => one.in_tone(tone).to_owned(),
            Self::Added(one) => format!("<:{}:{}>", one.name, one.id),
        }
    }

    fn code(&self) -> String {
        match self {
            Self::Drawn(one) => format!(":{}:", one.id),
            Self::Added(one) => format!(":{}:", one.name),
        }
    }

    fn name(&self) -> String {
        match self {
            Self::Drawn(one) => one.name.to_owned(),
            Self::Added(_) => self.code(),
        }
    }

    /// What's said of it under the pointer.
    fn hint(&self) -> String {
        match self {
            Self::Drawn(_) => self.code(),
            Self::Added(one) => format!("{} ({})", self.code(), one.guild),
        }
    }
}

/// Some of them, under what they're called.
struct Section {
    name: Option<SharedString>,
    sign: Sign,
    all: Range<usize>,
}

/// What leads to them.
enum Sign {
    Used,
    Guild(Guild),
    /// The first of them.
    First,
}

/// Where they are, for how wide it is.
#[derive(Clone, Copy, Default)]
struct Grid {
    columns: usize,
    width: f32,
}

impl Grid {
    fn new(width: f32) -> Self {
        let columns = (width / SIDE).floor().max(1.);
        Self { columns: columns as usize, width: width / columns }
    }

    /// Where each starts, and its rows, and where the last ends.
    fn starts<'a>(&'a self, sections: &'a [Section]) -> impl Iterator<Item = (f32, &'a Section)> {
        let mut at = AROUND.0;
        sections.iter().map(move |section| {
            let start = at;
            at += self.height(section);
            (start, section)
        })
    }

    fn height(&self, section: &Section) -> f32 {
        title(section) + section.all.len().div_ceil(self.columns) as f32 * SIDE
    }
}

fn title(section: &Section) -> f32 {
    if section.name.is_some() { TITLE } else { 0. }
}

pub struct EmojiPicker {
    known: Rc<dyn Around>,
    search: Entity<MessageBox>,
    all: Vec<One>,
    sections: Vec<Section>,
    /// What's searched for, once it's anything.
    wanted: Option<String>,
    tone: u8,
    has_tones: bool,
    /// The last one the pointer or the keyboard was at.
    seen: Option<usize>,
    /// The one the keyboard's at.
    at: usize,
    /// It should be scrolled to.
    reveal: bool,
    /// Which section should be scrolled to.
    goes_to: Option<usize>,
    grid: Grid,
    /// How far what leads to them is scrolled.
    kinds: ScrollHandle,
    place: Place,
    /// A GIF can be picked as well.
    has_gifs: bool,
    /// While they're shown instead.
    gifs: Option<Entity<GifPicker>>,
    keys: FocusHandle,
    focus: FocusHandle,
    /// Who has the keyboard again afterwards.
    before: Option<FocusHandle>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// What opened it: pressed again, that closes it.
    opener: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<Picked> for EmojiPicker {}

impl Focusable for EmojiPicker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

impl EmojiPicker {
    /// Open, and ready for what's searched for.
    pub fn new(
        known: Rc<dyn Around>,
        opener: Rc<Cell<Bounds<Pixels>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = Self::search(false, window, cx);
        let before = window.focused(cx);
        window.focus(&search.focus_handle(cx), cx);
        let mut this = Self {
            tone: known.used().map_or(0, Used::tone),
            known,
            search,
            all: Vec::new(),
            sections: Vec::new(),
            wanted: None,
            has_tones: false,
            seen: None,
            at: 0,
            reveal: false,
            goes_to: None,
            grid: Grid::default(),
            kinds: ScrollHandle::new(),
            place: Place::default(),
            has_gifs: false,
            gifs: None,
            keys: cx.focus_handle().tab_stop(true),
            focus: cx.focus_handle(),
            before,
            bounds: Rc::default(),
            opener,
        };
        this.show_all(cx);
        this
    }

    /// With GIFs too, if the server has any.
    pub fn with_gifs(mut self) -> Self {
        self.has_gifs = self.known.gifs().is_some();
        self
    }

    fn search(
        is_for_gifs: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<MessageBox> {
        let (label, hint) = match is_for_gifs {
            true => ("chat.emojiPicker.searchGifs", "chat.emojiPicker.searchKlipy"),
            false => ("chat.emojiPicker.searchEmoji", "chat.emojiPicker.searchPlaceholder"),
        };
        let (label, hint) = (cx.t(label), cx.t(hint));
        let search = cx.new(|cx| {
            let mut field = MessageBox::field(Field::Line, "", None, label, hint, window, cx);
            field.set_padding(size(px(8.), px(5.)));
            field
        });
        cx.subscribe(&search, |this, search, event, cx| {
            if let BoxEvent::Changed { edited: true } = event {
                match &this.gifs {
                    Some(gifs) => {
                        let words = search.read(cx).editor().text().to_string();
                        gifs.update(cx, |gifs, cx| gifs.search(&words, cx));
                        cx.notify();
                    }
                    None => this.find(cx),
                }
            }
        })
        .detach();
        search
    }

    /// To the GIFs, or back. What was searched for is forgotten.
    fn show_gifs(&mut self, is_wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.search = Self::search(is_wanted, window, cx);
        window.focus(&self.search.focus_handle(cx), cx);
        self.has_tones = false;
        let all = self.known.gifs().filter(|_| is_wanted).cloned();
        self.gifs = all.map(|all| {
            let gifs = cx.new(|_| GifPicker::new(all));
            cx.subscribe_in(&gifs, window, |this, _, Chosen(gif), window, cx| {
                cx.emit(Picked::Gif(gif.clone()));
                this.close(window, cx);
            })
            .detach();
            gifs
        });
        // As if it had just been emptied.
        self.find(cx);
    }

    /// Whether the keyboard's in it.
    fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    fn show_all(&mut self, cx: &App) {
        let most = self.known.used().map(|used| used.most(MOST)).unwrap_or_default();
        self.all = most.iter().filter_map(|id| One::of(id, &*self.known)).collect();
        let used = Section {
            name: Some(cx.t("chat.emojiPicker.frequent")),
            sign: Sign::Used,
            all: 0..self.all.len(),
        };
        self.sections = Vec::from_iter((!self.all.is_empty()).then_some(used));
        for (guild, added) in self.known.guilds().iter().flat_map(|guilds| guilds.with_emoji()) {
            let start = self.all.len();
            self.all.extend(added.iter().map(|one| One::Added(one.of(guild))));
            let (name, sign) = (Some(guild.name.clone().into()), Sign::Guild(guild.clone()));
            self.sections.push(Section { name, sign, all: start..self.all.len() });
        }
        for (name, kind) in &KINDS {
            let start = self.all.len();
            self.all.extend(kind.iter().map(One::Drawn));
            self.sections.push(Section {
                name: Some(cx.t(name)),
                sign: Sign::First,
                all: start..self.all.len(),
            });
        }
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let wanted = self.search.read(cx).editor().text().trim().to_owned();
        (self.at, self.seen, self.goes_to) = (0, None, None);
        self.place.set(Reach { at: px(0.), ..self.place.get() });
        if wanted.is_empty() {
            if self.wanted.take().is_some() {
                self.show_all(cx);
            }
        } else {
            let added = self.known.guilds().map(|guilds| guilds.find_emoji(&wanted, FOUND_ADDED));
            self.all = added.into_iter().flatten().map(One::Added).collect();
            self.all.extend(emoji::search(&wanted, FOUND).into_iter().map(One::Drawn));
            let all = 0..self.all.len();
            self.sections = vec![Section { name: None, sign: Sign::First, all }];
            self.wanted = Some(wanted);
        }
        cx.notify();
    }

    /// `stays`: more of them are picked.
    fn pick(&mut self, at: usize, stays: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(one) = self.all.get(at) else { return };
        if let Some(used) = self.known.used() {
            match one {
                One::Drawn(one) => used.used(one.id),
                One::Added(one) => used.used(&Used::custom_id(&one.id)),
            }
        }
        cx.emit(Picked::Emoji(one.written(self.tone)));
        if !stays {
            self.close(window, cx);
        }
    }

    /// Whether a place in the window is on it.
    pub fn contains(&self, at: Point<Pixels>) -> bool {
        self.bounds.get().contains(&at)
    }

    pub fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_keyboard(window, cx)
            && let Some(before) = &self.before
        {
            window.focus(before, cx);
        }
        cx.emit(Picked::Closed);
    }

    fn set_tone(&mut self, tone: u8, cx: &mut Context<Self>) {
        (self.tone, self.has_tones) = (tone, false);
        if let Some(used) = self.known.used() {
            used.set_tone(tone);
        }
        cx.notify();
    }

    // ---- keys

    /// Before the box that's searched in hears it.
    fn enter(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_searching = self.search.focus_handle(cx).is_focused(window);
        if event.keystroke.key == "enter" && is_searching {
            cx.stop_propagation();
            if self.gifs.is_none() && self.wanted.is_some() {
                self.pick(0, event.keystroke.modifiers.shift, window, cx);
            }
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            self.close(window, cx);
        }
    }

    /// From one to another: all of them are one stop for Tab.
    fn key_among(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        let Some(last) = self.all.len().checked_sub(1) else { return };
        if held.control || held.alt || held.platform {
            return;
        }
        let to = match event.keystroke.key.as_str() {
            "left" => self.at.saturating_sub(1),
            "right" => self.at + 1,
            "up" => self.row_beside(false),
            "down" => self.row_beside(true),
            "home" => 0,
            "end" => last,
            "enter" | "space" => {
                cx.stop_propagation();
                return self.pick(self.at, held.shift, window, cx);
            }
            _ => return,
        };
        cx.stop_propagation();
        self.at = to.min(last);
        (self.seen, self.reveal) = (Some(self.at), true);
        cx.notify();
    }

    /// The one over or under the one the keyboard's at, or the nearest there is.
    fn row_beside(&self, is_under: bool) -> usize {
        let columns = self.grid.columns.max(1);
        let is_in = |section: &Section| section.all.contains(&self.at);
        let Some(index) = self.sections.iter().position(is_in) else { return self.at };
        let all = &self.sections[index].all;
        let (row, column) = ((self.at - all.start) / columns, (self.at - all.start) % columns);
        let place = |all: &Range<usize>, row: usize| {
            (all.start + row * columns + column).min(all.end.saturating_sub(1))
        };
        let rows = |all: &Range<usize>| all.len().div_ceil(columns);
        if is_under {
            match self.sections.get(index + 1) {
                _ if row + 1 < rows(all) => place(all, row + 1),
                Some(next) => place(&next.all, 0),
                None => self.at,
            }
        } else if row > 0 {
            place(all, row - 1)
        } else {
            let before = index.checked_sub(1).map(|index| &self.sections[index].all);
            before.map_or(self.at, |all| place(all, rows(all).saturating_sub(1)))
        }
    }

    // ---- drawing

    /// Those that are seen, where they are.
    fn lay_out(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (above, beside, below) = AROUND;
        let grid = Grid::new(f32::from(bounds.size.width) - 2. * beside);
        self.grid = grid;
        let seen = f32::from(bounds.size.height);
        let long: f32 = self.sections.iter().map(|section| grid.height(section)).sum();
        let mut at = f32::from(self.place.get().at);
        if let Some(section) = self.goes_to.take() {
            at = grid.starts(&self.sections).nth(section).map_or(at, |(start, _)| start);
        }
        if std::mem::take(&mut self.reveal) {
            let found = grid.starts(&self.sections).find(|(_, one)| one.all.contains(&self.at));
            if let Some((start, section)) = found {
                let row = (self.at - section.all.start) / grid.columns;
                let top = start + title(section) + row as f32 * SIDE;
                // Not under what it's called, which stays on top.
                at = at.max(top + SIDE - seen).min(top - title(section));
            }
        }
        let furthest = px(above + long + below - seen);
        self.place.set(Reach { at: px(at), furthest, seen: px(seen) });
        let at = f32::from(self.place.get().at);
        let has_keys = self.keys.is_focused(window) && window.last_input_was_keyboard();
        let (mut cells, mut titles) = (Vec::new(), Vec::new());
        for (start, section) in grid.starts(&self.sections) {
            let end = start + grid.height(section);
            if end <= at || start >= at + seen {
                continue;
            }
            let first = start + title(section);
            let from = ((at - first) / SIDE).floor().max(0.) as usize * grid.columns;
            let to = ((at + seen - first) / SIDE).ceil().max(0.) as usize * grid.columns;
            let shown = section.all.clone().skip(from).take(to.saturating_sub(from));
            for index in shown {
                let (row, column) = {
                    let index = index - section.all.start;
                    ((index / grid.columns) as f32, (index % grid.columns) as f32)
                };
                let place = point(beside + column * grid.width, first + row * SIDE - at);
                let cell = self.cell(index, has_keys && index == self.at, cx);
                cells.push((cell, place, (grid.width, SIDE)));
            }
            if let Some(name) = &section.name {
                // It stays on top while any of them is seen.
                let top = start.max(at).min(end - TITLE) - at;
                let place = point(beside, top);
                let long = grid.width * grid.columns as f32;
                titles.push((name_of(name.clone(), cx), place, (long, TITLE)));
            }
        }
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let all = cells.into_iter().chain(titles);
            all.map(|(mut one, place, (width, height))| {
                let room =
                    size(AvailableSpace::Definite(px(width)), AvailableSpace::Definite(px(height)));
                let place = bounds.origin + point(px(place.x), px(place.y));
                one.prepaint_as_root(place, room, window, cx);
                one
            })
            .collect()
        })
    }

    fn cell(&self, index: usize, is_at: bool, cx: &Context<Self>) -> AnyElement {
        let one = &self.all[index];
        let over = colour(cx.colours().bg_elevated_hover);
        div()
            .id(("emoji", index))
            .role(Role::Button)
            .aria_label(one.name())
            .when(is_at, |it| it.aria_active_descendant().bg(over))
            .tooltip(tip(one.hint()))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .hover(|it| it.bg(over))
            .cursor_pointer()
            .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                if *is_over && this.seen != Some(index) {
                    this.seen = Some(index);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.pick(index, event.modifiers().shift, window, cx);
            }))
            .child(picture(&one.written(self.tone), px(28.), &*self.known))
            .when(index == 0, |it| it.named("first-emoji"))
            .into_any_element()
    }

    fn grid(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.all.is_empty() {
            let wanted = self.search.read(cx).editor().text();
            let nothing = cx.t_with("chat.emojiPicker.noMatch", &[("query", &wanted)]);
            return div()
                .flex_1()
                .p(px(24.))
                .text_center()
                .text_color(colour(cx.colours().fg_muted))
                .child(text(nothing))
                .into_any_element();
        }
        let this = cx.entity();
        let all = canvas(
            move |bounds, window, cx| this.update(cx, |this, cx| this.lay_out(bounds, window, cx)),
            |bounds, all, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for mut one in all {
                        one.paint(window, cx);
                    }
                });
            },
        );
        let scrolled = around("emoji", &self.place, Bar::Page, all, window, cx).size_full();
        div()
            .id("all")
            .track_focus(&self.keys)
            .on_key_down(cx.listener(Self::key_among))
            .relative()
            .flex_1()
            .min_w_0()
            .child(under_pointer())
            .child(scrolled)
            .named("emoji-grid")
            .into_any_element()
    }

    /// To what they are.
    fn kinds(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let over = colour(cx.colours().bg_elevated_hover);
        let all: Vec<_> = self.sections.iter().enumerate().collect();
        let all = all.into_iter().filter_map(|(index, section)| {
            let name = section.name.clone()?;
            // Unlit until the pointer's on it.
            let unlit = |by: f32| div().opacity(by).group_hover("kind", |it| it.opacity(1.));
            let sign = match &section.sign {
                Sign::Used => {
                    let shade = colour(cx.colours().fg_muted);
                    div().child(icon(icon::CLOCK).size(px(20.)).text_color(shade))
                }
                Sign::Guild(guild) => {
                    let shades = (colour(cx.colours().on_accent), colour(cx.colours().accent));
                    let look = guild_icon::Look { side: 22., corner: 11., letters: 9., shades };
                    let store = self.known.store().unwrap_or_default();
                    unlit(0.85).child(guild_icon::guild_icon(guild, look, &store))
                }
                Sign::First => {
                    let first = self.all[section.all.start].written(0);
                    unlit(0.75).child(picture(&first, px(20.), &*self.known))
                }
            };
            let focus = own_focus(("kind", index).into(), window, cx).tab_stop(true);
            let button = div()
                .id(("kind", index))
                .group("kind")
                .role(Role::Button)
                .aria_label(name.clone())
                .tooltip(tip(name))
                .track_focus(&focus)
                .relative()
                .flex_none()
                .p(px(4.))
                .rounded(px(4.))
                .hover(|it| it.bg(over))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.goes_to = Some(index);
                    cx.notify();
                }))
                .child(sign)
                .children(ring(&focus, 4., 0., window, cx));
            Some(button.when(index + 1 == self.sections.len(), |it| it.named("last-kind")))
        });
        let all: Vec<_> = all.collect();
        let all = div()
            .id("kinds")
            .role(Role::Navigation)
            .aria_label(cx.t("chat.emojiPicker.categoriesLabel"))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(4.))
            .py(px(6.))
            .children(all.into_iter().map(IntoElement::into_any_element));
        let edge = colour(cx.colours().border_dark);
        let all = scrolls("kinds-scrolled", &self.kinds, Bar::Hidden, all, window, cx);
        div().flex_none().h_full().border_r_1().border_color(edge).child(all.h_full())
    }

    fn tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut one = |name: &'static str, label: &'static str, is_gifs: bool| {
            let label = cx.t(label);
            tab(name, label, self.gifs.is_some() == is_gifs, false, window, cx)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_gifs(is_gifs, window, cx);
                }))
                .named(name)
        };
        let all = [
            one("emoji-tab", "chat.emojiPicker.emojiTab", false),
            one("gifs-tab", "chat.emojiPicker.gifsTab", true),
        ];
        let row = div().id("tabs").role(Role::TabList).aria_label(cx.t("chat.emojiPicker.tabs"));
        row.flex_none().flex().gap(px(4.)).pt(px(8.)).px(px(8.)).children(all)
    }

    /// The hand that shows which tone they have.
    fn tone_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let hand = emoji::by_id(HAND)?.in_tone(self.tone);
        let focus = own_focus("tone".into(), window, cx).tab_stop(true);
        let button = div()
            .id("tone")
            .role(Role::Button)
            .aria_label(cx.t("chat.emojiPicker.skinTone"))
            .aria_expanded(self.has_tones)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .p(px(4.))
            .rounded(px(4.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.has_tones = !this.has_tones;
                cx.notify();
            }))
            .child(picture(hand, px(24.), &*self.known))
            .children(ring(&focus, 4., 0., window, cx));
        Some(button.named("tone"))
    }

    fn tones(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let hand = emoji::by_id(HAND).filter(|_| self.has_tones)?;
        let colours = cx.colours();
        let over = colour(colours.bg_elevated_hover);
        let all: Vec<_> = (0..=5u8)
            .map(|tone| {
                let is_it = tone == self.tone;
                let focus = own_focus(("tone", u32::from(tone)).into(), window, cx).tab_stop(true);
                div()
                    .id(("tone", u32::from(tone)))
                    .role(Role::MenuItemRadio)
                    .aria_label(cx.t_with("chat.emojiPicker.skinToneNumber", &[("number", &tone)]))
                    .aria_toggled(if is_it { Toggled::True } else { Toggled::False })
                    .track_focus(&focus)
                    .relative()
                    .p(px(4.))
                    .rounded(px(4.))
                    .hover(|it| it.bg(over))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.set_tone(tone, cx);
                        // What was pressed is gone.
                        window.focus(&this.search.focus_handle(cx), cx);
                    }))
                    .child(picture(hand.in_tone(tone), px(24.), &*self.known))
                    .children(ring(&focus, 4., 0., window, cx))
                    .when(tone == 5, |it| it.named("last-tone"))
            })
            .collect();
        let near = crate::ui::falls(colours.shadow, 4., 12.);
        let menu = div().absolute().top(px(42.)).right(px(8.)).occlude();
        let menu = menu.flex().flex_col().p(px(4.)).rounded(px(6.)).shadow(vec![near]);
        Some(menu.bg(colour(colours.bg_base)).children(all))
    }

    /// What the one that's pointed at is written as.
    fn shown(&self, cx: &App) -> Div {
        let colours = cx.colours();
        let line = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(44.))
            .px(px(10.))
            .py(px(6.))
            .border_t_1()
            .border_color(colour(colours.border_dark))
            .bg(colour(colours.bg_subtle))
            .rounded_b(px(8.))
            .text_size(px(14.))
            .line_height(px(21.));
        match self.seen.and_then(|at| self.all.get(at)) {
            Some(one) => {
                let shown = picture(&one.written(self.tone), px(28.), &*self.known);
                let code = div().min_w_0().truncate().child(text(one.code()));
                let from = match one {
                    One::Added(one) => {
                        Some(cx.t_with("chat.emojiPicker.from", &[("guild", &one.guild)]))
                    }
                    One::Drawn(_) => None,
                };
                let from = from.map(|from| {
                    let shade = colour(colours.fg_muted);
                    let from = div().ml_auto().min_w_0().truncate().child(text(from));
                    from.text_size(px(12.)).text_color(shade)
                });
                line.child(div().flex_none().child(shown)).child(code).children(from)
            }
            None => line.child(text(cx.t("chat.emojiPicker.pick"))),
        }
    }
}

/// Over some of them.
fn name_of(name: SharedString, cx: &App) -> AnyElement {
    let colours = cx.colours();
    div()
        .size_full()
        .pt(px(6.))
        .bg(colour(colours.bg_elevated))
        .text_size(px(11.))
        .line_height(px(13.2))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(colours.fg_muted))
        .child(text(name))
        .into_any_element()
}

impl Render for EmojiPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let edge = colour(colours.border_dark);
        let has_words = !self.search.read(cx).editor().text().is_empty();
        let clear = has_words.then(|| {
            let shade = colour(colours.fg);
            div()
                .id("clear")
                .role(Role::Button)
                .aria_label(cx.t("settings.nav.clearSearch"))
                .flex_none()
                .w(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                // Whoever searches goes on.
                .on_mouse_down(MouseButton::Left, |_, window: &mut Window, _| {
                    window.prevent_default();
                })
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.search.update(cx, |search, cx| search.empty(cx));
                }))
                .child(icon(icon::XMARK).size(px(12.)).text_color(shade))
                .named("clear-search")
        });
        let search = div()
            .flex()
            .flex_1()
            .min_w_0()
            .rounded(px(4.))
            .bg(colour(colours.bg_base))
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .children(clear)
            .named("emoji-search");
        let header = div()
            .flex_none()
            .flex()
            .gap(px(8.))
            .p(px(8.))
            .border_b_1()
            .border_color(edge)
            .child(search)
            .children(if self.gifs.is_none() { self.tone_button(window, cx) } else { None });
        let tabs = self.has_gifs.then(|| self.tabs(window, cx));
        let body = match self.gifs.clone() {
            Some(gifs) => div().flex_1().min_h_0().flex().flex_col().child(gifs),
            None => {
                let kinds = self.wanted.is_none().then(|| self.kinds(window, cx));
                let body = div().flex_1().min_h_0().flex();
                body.children(kinds).child(self.grid(window, cx))
            }
        };
        let bounds = self.bounds.clone();
        let this = cx.weak_entity();
        // Whatever's pressed outside of it gets the press as well.
        let outside = canvas(
            move |at, _, _| bounds.set(at),
            move |_, (), window, _| {
                window.on_mouse_event(move |press: &MouseDownEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }
                    let _ = this.update(cx, |this, cx| {
                        let is_in = |bounds: &Rc<Cell<Bounds<Pixels>>>| {
                            bounds.get().contains(&press.position)
                        };
                        if !is_in(&this.bounds) && !is_in(&this.opener) {
                            this.close(window, cx);
                        }
                    });
                });
            },
        );
        let comes = Animation::new(Duration::from_secs_f32(DURATION_BASE / 1000.));
        div()
            .id("emoji-picker")
            .role(Role::Dialog)
            .aria_label(cx.t("chat.emojiPicker.label"))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::enter))
            .on_key_down(cx.listener(Self::key))
            .occlude()
            .relative()
            .w(px(if self.gifs.is_some() { WIDER } else { WIDTH }))
            .h(height(window))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(edge)
            .bg(colour(colours.bg_elevated))
            .shadow(lifted(colours))
            .text_color(colour(colours.fg))
            .child(outside.absolute().inset(px(-1.)))
            .children(tabs)
            .child(header)
            .child(body)
            .children(self.gifs.is_none().then(|| self.shown(cx)))
            .children(self.tones(window, cx))
            .named("emoji-picker")
            .with_animation("comes", comes.with_easing(ease_out), |it, at| it.opacity(at))
    }
}
