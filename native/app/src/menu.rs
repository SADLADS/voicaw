//! Menus: under what was clicked, with submenus beside their rows (`components/ContextMenu.jsx`). The window's
//! [`Frame`](crate::frame::Frame) draws the one that's open, over everything else.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, Bounds, Context, DismissEvent, EventEmitter,
    FocusHandle, Focusable, KeyDownEvent, Modifiers, MouseDownEvent, MouseMoveEvent, Pixels,
    Render, Role, ScrollHandle, SharedString, Task, Toggled, Window, anchored, canvas, deferred,
    div, point, prelude::*, px,
};
use voicaw_client::theme::{Colours, DURATION_BASE, RADIUS_LG, RADIUS_SM, TEXT_MD, TEXT_SM};

use crate::assets::icon;
use crate::look::Looks;
use crate::named::Named;
use crate::scroll::{Bar, scrolls, show_row};
use crate::ui::{colour, ease_out, icon, lifted, text, tip};

/// How near the window's edges it comes.
const MARGIN: f32 = 8.;
const PADDING: f32 = 6.;
const LOWEST_WIDTH: f32 = 210.;
/// Between those shown by themselves.
const PICTURE_GAP: f32 = 4.;

/// What picking something comes to: the menu closes once it's done, or says why it isn't.
pub type Picked = Task<Result<(), SharedString>>;

type Pick = Rc<dyn Fn(Modifiers, &mut Window, &mut App) -> Picked>;

type Picture = Rc<dyn Fn() -> AnyElement>;

pub enum Entry {
    Item(Item),
    Line,
    /// Says something of the rest, in bold after an icon if it has one.
    Words(Option<&'static str>, SharedString),
}

pub struct Item {
    label: SharedString,
    hint: Option<SharedString>,
    icon: Option<&'static str>,
    /// Shown by itself, with what the pointer's told: those before the first one without go beside each other, over
    /// the rest.
    picture: Option<(Picture, SharedString)>,
    is_danger: bool,
    /// What most come for.
    is_accent: bool,
    is_disabled: bool,
    /// One of several to choose from: whether it's the one.
    chosen: Option<bool>,
    does: Does,
}

enum Does {
    Nothing,
    Pick(Pick),
    Open(Rc<[Entry]>),
}

impl Item {
    pub fn new(label: impl Into<SharedString>) -> Self {
        let label = label.into();
        Self {
            label,
            hint: None,
            icon: None,
            picture: None,
            is_danger: false,
            is_accent: false,
            is_disabled: false,
            chosen: None,
            does: Does::Nothing,
        }
    }

    /// A line under it.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn picture(
        mut self,
        picture: impl Fn() -> AnyElement + 'static,
        name: impl Into<SharedString>,
        is_on: bool,
    ) -> Self {
        self.picture = Some((Rc::new(picture), name.into()));
        self.chosen = Some(is_on);
        self
    }

    pub fn danger(mut self) -> Self {
        self.is_danger = true;
        self
    }

    pub fn accent(mut self) -> Self {
        self.is_accent = true;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    pub fn chosen(mut self, is_chosen: bool) -> Self {
        self.chosen = Some(is_chosen);
        self
    }

    /// Something that's done at once.
    pub fn on_pick(self, pick: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_pick_waiting(move |_, window, cx| {
            pick(window, cx);
            Task::ready(Ok(()))
        })
    }

    /// Something that may take a while, or go wrong. Given what was held: with Shift, some don't ask first.
    pub fn on_pick_waiting(
        mut self,
        pick: impl Fn(Modifiers, &mut Window, &mut App) -> Picked + 'static,
    ) -> Self {
        self.does = Does::Pick(Rc::new(pick));
        self
    }

    /// Those can't have submenus of their own.
    pub fn submenu(mut self, entries: impl IntoIterator<Item = Entry>) -> Self {
        self.does = Does::Open(entries.into_iter().collect());
        self
    }

    fn opens(&self) -> Option<&Rc<[Entry]>> {
        match &self.does {
            Does::Open(entries) => Some(entries),
            _ => None,
        }
    }
}

impl From<Item> for Entry {
    fn from(item: Item) -> Self {
        Self::Item(item)
    }
}

/// How many are shown by themselves, over the rest.
fn count_pictures(entries: &[Entry]) -> usize {
    let is_one = |entry: &&Entry| matches!(entry, Entry::Item(item) if item.picture.is_some());
    entries.iter().take_while(is_one).count()
}

/// The menu itself, or its submenu.
#[derive(Default)]
struct Panel {
    /// The row the keyboard's at.
    at: Option<usize>,
    /// The row under the pointer.
    under: Option<usize>,
    scroll: ScrollHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

struct Open {
    /// Which row it's of, and where that was.
    row: usize,
    beside: Bounds<Pixels>,
    panel: Panel,
}

pub struct Menu {
    label: SharedString,
    entries: Rc<[Entry]>,
    anchor: Bounds<Pixels>,
    panel: Panel,
    open: Option<Open>,
    /// What's picked isn't done yet.
    doing: Option<Task<()>>,
    trouble: Option<SharedString>,
    /// It's over what it's of, with its icons first.
    is_over: bool,
    /// Of the left side: in its colours, and as wide as that instead of as what's in it.
    side: Option<Pixels>,
    /// This wide, and ending where what it's of does.
    ends_at: Option<Pixels>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Menu {
    /// `anchor`: what it's of, or a place without a size. `label`: for screen readers.
    pub fn new(
        label: SharedString,
        anchor: Bounds<Pixels>,
        entries: impl IntoIterator<Item = Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                cx.emit(DismissEvent);
            }
        })
        .detach();
        cx.observe_window_bounds(window, |_, _, cx| cx.emit(DismissEvent)).detach();
        let entries: Rc<[Entry]> = entries.into_iter().collect();
        let panel = Panel::default();
        // A long one begins at what's chosen.
        let is_chosen =
            |entry: &Entry| matches!(entry, Entry::Item(item) if item.chosen == Some(true));
        if let Some(row) = entries.iter().position(is_chosen) {
            let row = row.saturating_sub(count_pictures(&entries));
            // Once it's drawn: before that nobody knows where its rows are.
            // The next frame begins before that.
            cx.on_next_frame(window, move |_, window, cx| {
                cx.on_next_frame(window, move |this, _, cx| {
                    show_row(&this.panel.scroll, row);
                    cx.notify();
                });
                cx.notify();
            });
        }
        Self {
            label,
            entries,
            anchor,
            panel,
            open: None,
            doing: None,
            trouble: None,
            is_over: false,
            side: None,
            ends_at: None,
            focus: cx.focus_handle(),
        }
    }

    /// Over what it's of instead of under it, as a button at the window's bottom needs it.
    pub fn over(mut self) -> Self {
        self.is_over = true;
        self
    }

    /// Of the left side, and as wide as that.
    pub fn on_side(mut self, width: Pixels) -> Self {
        self.side = Some(width);
        self
    }

    /// This wide, with its right edge under that of what it's of.
    pub fn at_end(mut self, width: Pixels) -> Self {
        self.ends_at = Some(width);
        self
    }

    fn colours(&self, cx: &App) -> &'static Colours {
        if self.side.is_some() { cx.side_colours() } else { cx.colours() }
    }

    /// The submenu's if that's open and `is_sub`, else the menu's.
    fn side(&mut self, is_sub: bool) -> Option<(Rc<[Entry]>, &mut Panel)> {
        if !is_sub {
            return Some((self.entries.clone(), &mut self.panel));
        }
        let open = self.open.as_mut()?;
        let Entry::Item(item) = &self.entries[open.row] else { return None };
        Some((item.opens()?.clone(), &mut open.panel))
    }

    fn open_submenu(
        &mut self,
        row: usize,
        beside: Bounds<Pixels>,
        by_key: bool,
        cx: &mut Context<Self>,
    ) {
        if self.open.as_ref().is_none_or(|open| open.row != row) {
            self.open = Some(Open { row, beside, panel: Panel::default() });
        }
        if by_key {
            self.step(true, 1, cx);
        }
        cx.notify();
    }

    fn pick(
        &mut self,
        is_sub: bool,
        row: usize,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.doing.is_some() {
            return;
        }
        let anchor = self.anchor;
        let Some((entries, panel)) = self.side(is_sub) else { return };
        let Some(Entry::Item(item)) = entries.get(row) else { return };
        let pick = match &item.does {
            _ if item.is_disabled => return,
            Does::Pick(pick) => pick.clone(),
            Does::Open(_) => {
                let beside =
                    panel.scroll.bounds_for_item(row - count_pictures(&entries)).unwrap_or(anchor);
                return self.open_submenu(row, beside, by_key, cx);
            }
            Does::Nothing => return cx.emit(DismissEvent),
        };
        self.trouble = None;
        let done = pick(window.modifiers(), window, cx);
        self.doing = Some(cx.spawn(async move |menu, cx| {
            let done = done.await;
            // It may have been closed meanwhile.
            let _ = menu.update(cx, |menu, cx| {
                menu.doing = None;
                match done {
                    Ok(()) => cx.emit(DismissEvent),
                    Err(trouble) => {
                        menu.trouble = Some(trouble);
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }

    /// To the next row that can be picked, round the end.
    fn step(&mut self, is_sub: bool, by: isize, cx: &mut Context<Self>) {
        let Some((entries, panel)) = self.side(is_sub) else { return };
        let rows: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| matches!(entry, Entry::Item(item) if !item.is_disabled))
            .map(|(row, _)| row)
            .collect();
        let from = panel.at.or(panel.under).and_then(|at| rows.iter().position(|row| *row == at));
        let next = match from {
            Some(from) => (from as isize + by).rem_euclid(rows.len() as isize) as usize,
            None if by > 0 => 0,
            None => rows.len().saturating_sub(1),
        };
        let Some(row) = rows.get(next) else { return };
        panel.at = Some(*row);
        if let Some(row) = row.checked_sub(count_pictures(&entries)) {
            show_row(&panel.scroll, row);
        }
        cx.notify();
    }

    fn on_key(&mut self, key: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // While it's open nothing else hears the keyboard.
        cx.stop_propagation();
        let is_sub = self.open.as_ref().is_some_and(|open| open.panel.at.is_some());
        match key.keystroke.key.as_str() {
            "escape" if self.open.is_some() => {
                self.open = None;
                cx.notify();
            }
            "escape" => cx.emit(DismissEvent),
            "left" if is_sub => {
                let row = self.open.take().map(|open| open.row);
                self.panel.at = row;
                cx.notify();
            }
            "down" => self.step(is_sub, 1, cx),
            "up" => self.step(is_sub, -1, cx),
            "tab" => self.step(is_sub, if key.keystroke.modifiers.shift { -1 } else { 1 }, cx),
            name @ ("right" | "enter" | "space") => {
                let Some((entries, panel)) = self.side(is_sub) else { return };
                let Some(row) = panel.at else { return };
                let opens = matches!(&entries[row], Entry::Item(item) if item.opens().is_some());
                if opens || name != "right" {
                    self.pick(is_sub, row, true, window, cx);
                }
            }
            _ => {}
        }
    }

    fn pictured(
        &self,
        row: usize,
        item: &Item,
        (picture, name): &(Picture, SharedString),
        cx: &Context<Self>,
    ) -> AnyElement {
        let colours = self.colours(cx);
        // As much as there's room for, beside each other.
        let count = count_pictures(&self.entries) as f32;
        let room = self.panel.bounds.get().size.width.max(px(LOWEST_WIDTH));
        let room = room - px(2. * (1. + PADDING + 2.) + PICTURE_GAP * (count - 1.));
        // Rounded down: they never make it wider themselves.
        let side = (room / count).floor().min(px(38.));
        let is_on = item.chosen == Some(true);
        let edge = match () {
            () if is_on => colour(colours.accent),
            () if self.panel.at == Some(row) => colour(colours.border_dark),
            () => gpui::transparent_black(),
        };
        let is_lit = is_on || self.panel.at == Some(row);
        let behind = if is_lit { colours.accent_soft } else { colours.bg_elevated_hover };
        div()
            .id(("picture", row))
            .role(Role::MenuItemCheckBox)
            .aria_label(item.label.clone())
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .when(self.panel.at == Some(row), |it| it.aria_active_descendant())
            .tooltip(tip(name.clone()))
            .flex_none()
            .size(side)
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(edge)
            .rounded_full()
            .bg(colour(behind))
            .when(!is_on, |it| {
                it.hover(|it| {
                    it.border_color(colour(colours.border_dark)).bg(colour(colours.accent_soft))
                })
            })
            .on_click(
                cx.listener(move |menu, _, window, cx| menu.pick(false, row, false, window, cx)),
            )
            .child(picture())
            .named("picture")
            .into_any_element()
    }

    fn row(&self, is_sub: bool, row: usize, item: &Item, cx: &Context<Self>) -> AnyElement {
        if let Some(picture) = &item.picture {
            return self.pictured(row, item, picture, cx);
        }
        let colours = self.colours(cx);
        let panel = match &self.open {
            Some(open) if is_sub => &open.panel,
            _ => &self.panel,
        };
        let is_open = !is_sub && self.open.as_ref().is_some_and(|open| open.row == row);
        let is_under = panel.under == Some(row) && !item.is_disabled;
        let is_at = panel.at == Some(row);
        let (behind, front) = match () {
            // Under the pointer too.
            () if is_open => (Some(colours.bg_elevated_hover), colours.fg),
            () if is_under && item.is_danger => (Some(colours.danger), colours.on_accent),
            () if is_under && item.is_accent => (Some(colours.accent), colours.fg),
            () if is_under => (Some(colours.accent), colours.on_accent),
            () if is_at => (Some(colours.bg_elevated_hover), colours.fg),
            () if item.is_accent => (None, colours.accent_text),
            () if item.is_danger => (None, colours.danger_text),
            () => (None, colours.fg_muted),
        };
        let front = colour(front);
        let end = match (&item.does, item.chosen, item.icon) {
            (Does::Open(_), ..) => Some(
                icon(icon::CHEVRON_RIGHT).size(px(TEXT_MD)).text_color(front).into_any_element(),
            ),
            (_, Some(is_chosen), _) => {
                let (line, inside) = match is_chosen {
                    true if is_under => (front, colour(colours.accent)),
                    true => (colour(colours.accent), colour(colours.accent)),
                    false => (front, gpui::transparent_black()),
                };
                let tick = icon(icon::CHECK).size(px(10.)).text_color(colour(colours.on_accent));
                let ring =
                    div().size(px(18.)).rounded_full().border_2().border_color(line).bg(inside);
                Some(
                    ring.flex()
                        .items_center()
                        .justify_center()
                        .when(is_chosen, |ring| ring.child(tick))
                        .into_any_element(),
                )
            }
            (_, None, Some(path)) if !self.is_over => Some(
                icon(path)
                    .size(px(TEXT_MD * icon::wide(path)))
                    .text_color(front)
                    .into_any_element(),
            ),
            _ => None,
        };
        let hint = item.hint.clone().map(|hint| {
            let front = if is_under { front } else { colour(colours.fg_muted) };
            div()
                .ml(px(5.))
                .text_size(px(TEXT_SM))
                .font_weight(gpui::FontWeight::NORMAL)
                .text_color(front)
                .opacity(0.85)
                .child(text(hint))
        });
        let first = item.icon.filter(|_| self.is_over).map(|path| {
            let sign = icon(path).size(px(TEXT_MD * icon::wide(path))).text_color(front);
            div().flex_none().w(px(TEXT_MD * 1.25)).flex().justify_center().child(sign)
        });
        let has_submenu = item.opens().is_some();
        div()
            .id((if is_sub { "sub-row" } else { "row" }, row))
            .role(if item.chosen.is_some() { Role::MenuItemRadio } else { Role::MenuItem })
            .aria_label(item.label.clone())
            .named_as(|| item.label.to_string())
            .when_some(item.hint.clone(), |it, hint| it.aria_description(hint))
            .when_some(item.chosen, |it, is_chosen| it.aria_toggled(if is_chosen { Toggled::True } else { Toggled::False }))
            .when(has_submenu, |it| it.aria_expanded(is_open))
            .when(is_at, |it| it.aria_active_descendant())
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .when(!self.is_over, |it| it.justify_between())
            .gap(px(if self.is_over { 10. } else { 12. }))
            .px(px(8.))
            .py(px(if self.is_over { 8. } else { 7. }))
            .rounded(px(RADIUS_SM))
            .text_color(front)
            .when_some(behind, |it, behind| it.bg(colour(behind)))
            .when(item.is_disabled, |it| it.opacity(0.6))
            .children(first)
            .child(div().min_w_0().flex().flex_col().child(text(item.label.clone())).children(hint))
            .children(end.map(|end| div().flex_none().child(end)))
            .on_mouse_move(cx.listener(move |menu, _: &MouseMoveEvent, _, cx| {
                if is_sub {
                    menu.panel.under = None;
                }
                let Some((entries, panel)) = menu.side(is_sub) else { return };
                if panel.under == Some(row) {
                    return;
                }
                (panel.under, panel.at) = (Some(row), None);
                let beside = panel.scroll.bounds_for_item(row - count_pictures(&entries)).unwrap_or_default();
                let opens = matches!(&entries[row], Entry::Item(item) if item.opens().is_some() && !item.is_disabled);
                if opens {
                    menu.open_submenu(row, beside, false, cx);
                } else if !is_sub {
                    menu.open = None;
                }
                cx.notify();
            }))
            .on_hover(cx.listener(move |menu, is_over: &bool, _, cx| {
                let Some((_, panel)) = menu.side(is_sub).filter(|_| !is_over) else { return };
                if panel.under == Some(row) {
                    panel.under = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |menu, _, window, cx| menu.pick(is_sub, row, false, window, cx)))
            .into_any_element()
    }

    fn panel(
        &self,
        is_sub: bool,
        entries: &[Entry],
        panel: &Panel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = self.colours(cx);
        let rows = entries.iter().enumerate().map(|(row, entry)| match entry {
            Entry::Item(item) => self.row(is_sub, row, item, cx),
            Entry::Line => div()
                .flex_none()
                .h(px(1.))
                .mx(px(6.))
                .my(px(4.))
                .bg(colour(colours.border_dark))
                .into_any_element(),
            Entry::Words(path, words) => {
                let front = colour(colours.fg_muted);
                let sign = path.map(|path| {
                    let sign = icon(path).size(px(TEXT_SM * icon::wide(path))).text_color(front);
                    div().flex_none().w(px(TEXT_SM * 1.25)).flex().justify_center().child(sign)
                });
                let weight = if path.is_some() { 700. } else { 500. };
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .px(px(8.))
                    .py(px(6.))
                    .text_size(px(TEXT_SM))
                    .font_weight(gpui::FontWeight(weight))
                    .text_color(front)
                    .children(sign)
                    .child(text(words.clone()))
                    .into_any_element()
            }
        });
        let mut pictures: Vec<_> = rows.collect();
        let rows = pictures.split_off(count_pictures(entries));
        let bounds = panel.bounds.clone();
        let label = match &self.open {
            Some(open) if is_sub => match &self.entries[open.row] {
                Entry::Item(item) => item.label.clone(),
                Entry::Line | Entry::Words(..) => self.label.clone(),
            },
            _ => self.label.clone(),
        };
        let room = window.viewport_size() - gpui::size(px(2. * MARGIN), px(2. * MARGIN));
        let pictures = (!pictures.is_empty()).then(|| {
            div()
                .flex_none()
                .flex()
                .justify_between()
                .gap(px(PICTURE_GAP))
                .pt(px(2.))
                .px(px(2.))
                .pb(px(8.))
                .mb(px(4.))
                .border_b_1()
                .border_color(colour(colours.border_dark))
                .children(pictures)
        });
        let list = div().id("inside").flex().flex_col().children(rows);
        let id = if is_sub { "sub-rows" } else { "rows" };
        let list = scrolls(id, &panel.scroll, Bar::Page, list, window, cx);
        div()
            .id(if is_sub { "submenu" } else { "menu" })
            .named(if is_sub { "submenu" } else { "menu" })
            .role(Role::Menu)
            .aria_label(label)
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(if self.is_over { 190. } else { LOWEST_WIDTH }))
            .max_w(px(280.).min(room.width))
            .when_some(self.side.or(self.ends_at).filter(|_| !is_sub), |it, width| {
                it.w(width).max_w(width)
            })
            .max_h(room.height)
            .p(px(PADDING))
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(colour(colours.border_dark))
            .bg(colour(colours.popup))
            .shadow(lifted(colours))
            .text_size(px(TEXT_MD))
            .font_weight(gpui::FontWeight::MEDIUM)
            .child(canvas(move |at, _, _| bounds.set(at), |_, (), _, _| {}).absolute().size_full())
            .children(pictures)
            .child(list)
            .when(!is_sub, |it| {
                it.children(self.trouble.clone().map(|trouble| {
                    div()
                        .id("trouble")
                        .role(Role::Alert)
                        .aria_label(trouble.clone())
                        .px(px(8.))
                        .py(px(6.))
                        .text_color(colour(colours.danger_text))
                        .child(text(trouble))
                }))
            })
            .with_animation(
                if is_sub { "submenu-comes" } else { "menu-comes" },
                Animation::new(Duration::from_secs_f32(DURATION_BASE / 1000.))
                    .with_easing(ease_out),
                |it, done| it.opacity(done).top(px(-4. * (1. - done))),
            )
            .into_any_element()
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let place = |it: AnyElement, target: Bounds<Pixels>, corner: Anchor, offset| {
            // Relative, for the few pixels it comes from.
            let it = div().relative().child(it);
            let placed = anchored().attach(target, corner).anchor(Anchor::TopLeft).offset(offset);
            placed.snap_to_window_with_margin(px(MARGIN)).child(it)
        };
        let gap = if self.anchor.size.height > px(0.) { px(6.) } else { px(0.) };
        let menu = self.panel(false, &self.entries, &self.panel, window, cx);
        let submenu = self.open.as_ref().and_then(|open| {
            let Entry::Item(item) = &self.entries[open.row] else { return None };
            let submenu = self.panel(true, item.opens()?, &open.panel, window, cx);
            // Past the menu's own padding and a little more, its first row beside this one.
            Some(place(
                submenu,
                open.beside,
                Anchor::TopRight,
                point(px(PADDING + 4.), px(-PADDING)),
            ))
        });
        deferred(
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::on_key))
                .child(if self.is_over {
                    let placed = anchored().attach(self.anchor, Anchor::TopLeft);
                    let placed = placed.anchor(Anchor::BottomLeft).offset(point(px(0.), px(-8.)));
                    let placed = placed.snap_to_window_with_margin(px(MARGIN));
                    placed.child(div().relative().child(menu)).into_any_element()
                } else {
                    let under = point(px(0.), gap);
                    let mut of = self.anchor;
                    if let Some(width) = self.ends_at {
                        of.origin.x = of.right() - width;
                    }
                    place(menu, of, Anchor::BottomLeft, under).into_any_element()
                })
                .children(submenu)
                // Whatever's pressed outside of it gets the press as well.
                .child(canvas(|_, _, _| {}, {
                    let menu = cx.weak_entity();
                    move |_, (), window, _| {
                        window.on_mouse_event(move |press: &MouseDownEvent, phase, _, cx| {
                            if !phase.capture() {
                                return;
                            }
                            let _ = menu.update(cx, |menu, cx| {
                                let is_in =
                                    |panel: &Panel| panel.bounds.get().contains(&press.position);
                                let in_submenu =
                                    menu.open.as_ref().is_some_and(|open| is_in(&open.panel));
                                if !is_in(&menu.panel) && !in_submenu {
                                    cx.emit(DismissEvent);
                                }
                            });
                        });
                    }
                })),
        )
        .with_priority(1)
    }
}

/// Opens one. Another that's open closes.
pub fn open(
    label: impl Into<SharedString>,
    anchor: Bounds<Pixels>,
    entries: impl IntoIterator<Item = Entry>,
    window: &mut Window,
    cx: &mut App,
) {
    let menu = cx.new(|cx| Menu::new(label.into(), anchor, entries, window, cx));
    show(menu, window, cx);
}

/// One that's been made.
pub fn show(menu: gpui::Entity<Menu>, window: &mut Window, cx: &mut App) {
    if let Some(Some(frame)) = window.root::<crate::frame::Frame>() {
        // After the click that asked for it, which gives the keyboard to what was clicked.
        window.defer(cx, move |window, cx| {
            frame.update(cx, |frame, cx| frame.show_menu(menu, window, cx))
        });
    }
}

/// For a right click: where the pointer is.
pub fn at(position: gpui::Point<Pixels>) -> Bounds<Pixels> {
    Bounds { origin: position, size: gpui::Size::default() }
}
