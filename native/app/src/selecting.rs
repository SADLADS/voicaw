//! Selecting what's said with the mouse, over several messages too, and copying it. A window has one selection, as in
//! a browser: starting one lets go of the one before.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Bounds, ClipboardItem, Context, DispatchPhase, Entity,
    FocusHandle, Global, HitboxBehavior, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, WeakEntity, Window, canvas, div, prelude::*, px,
};
use voicaw_client::editor::words::word_at;

use crate::rich_text::Paragraph;

/// Somewhere in what's said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// Those further down are greater.
    pub item: u64,
    pub line: usize,
    pub at: usize,
}

/// What it's all said in: most of it may not be drawn.
pub trait Said {
    /// What's copied from one place to another.
    fn copied(&self, range: Range<Place>, cx: &mut App) -> String;
    /// From its start to its end.
    fn all(&self, cx: &mut App) -> Option<Range<Place>>;
}

/// A line as it's drawn now.
struct Drawn {
    item: u64,
    line: usize,
    paragraph: Rc<Paragraph>,
    bounds: Bounds<Pixels>,
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Character,
    Word,
    Line,
}

pub struct Selection {
    said: Rc<dyn Said>,
    drawn: Vec<Drawn>,
    /// What was pressed first: the other end goes on from it.
    first: Range<Place>,
    selected: Range<Place>,
    /// While the button's held.
    selecting: Option<Unit>,
    /// The last press went on to select something, so it wasn't one of what's under it.
    was_dragged: bool,
    focus: FocusHandle,
}

/// The one that something was last selected in.
#[derive(Default)]
struct Latest(Option<WeakEntity<Selection>>);

impl Global for Latest {}

fn latest(cx: &mut App) -> Option<Entity<Selection>> {
    cx.default_global::<Latest>().0.as_ref()?.upgrade()
}

/// Something else has a cursor now.
pub fn let_go(cx: &mut App) {
    if let Some(latest) = latest(cx) {
        latest.update(cx, Selection::clear);
    }
}

/// A key that nothing had a use for. Says whether it did something.
pub fn key(event: &KeyDownEvent, window: &Window, cx: &mut App) -> bool {
    let held = event.keystroke.modifiers;
    if !held.control || held.alt || held.shift || held.platform {
        return false;
    }
    let Some(selection) = latest(cx) else { return false };
    match event.keystroke.key.as_str() {
        "c" | "insert" => {
            let text = Selection::text(&selection, cx);
            let is_any = text.is_some();
            text.into_iter().for_each(|it| cx.write_to_clipboard(ClipboardItem::new_string(it)));
            is_any
        }
        "a" if selection.read(cx).focus.contains_focused(window, cx) => {
            let said = selection.read(cx).said.clone();
            let Some(all) = said.all(cx) else { return false };
            selection.update(cx, |this, cx| {
                this.first = all.start..all.start;
                this.select(all, cx);
            });
            keep(&selection, cx);
            true
        }
        _ => false,
    }
}

/// Linux keeps what was last selected for the middle mouse button.
fn keep(selection: &Entity<Selection>, cx: &mut App) {
    if cfg!(target_os = "linux")
        && let Some(text) = Selection::text(selection, cx)
    {
        #[cfg(target_os = "linux")]
        cx.write_to_primary(ClipboardItem::new_string(text));
        #[cfg(not(target_os = "linux"))]
        drop(text);
    }
}

impl Selection {
    pub fn new(said: Rc<dyn Said>, cx: &mut App) -> Entity<Self> {
        let focus = cx.focus_handle();
        cx.new(|_| Self {
            said,
            drawn: Vec::new(),
            first: Range::default(),
            selected: Range::default(),
            selecting: None,
            was_dragged: false,
            focus,
        })
    }

    /// What's selected of a line, `length` long, and whether the selection goes on after it.
    pub fn of_line(&self, item: u64, line: usize, length: usize) -> Option<(Range<usize>, bool)> {
        let (start, end) = (self.selected.start, self.selected.end);
        let here = (item, line);
        if start == end || here < (start.item, start.line) || here > (end.item, end.line) {
            return None;
        }
        let from = if here == (start.item, start.line) { start.at.min(length) } else { 0 };
        let goes_on = here < (end.item, end.line);
        let to = if goes_on { length } else { end.at.min(length) };
        Some((from..to.max(from), goes_on))
    }

    /// What's selected of an item, to know if it changed.
    pub fn of_item(&self, item: u64) -> Option<(Place, Place)> {
        let Range { start, end } = self.selected;
        let is_in = start != end && start.item <= item && item <= end.item;
        let (first, last) =
            (Place { item, ..Place::default() }, Place { item: item + 1, ..Place::default() });
        is_in.then(|| (start.max(first), end.min(last)))
    }

    /// Whether something of these is selected.
    pub fn is_in(&self, items: Range<u64>) -> bool {
        let Range { start, end } = self.selected;
        start != end && start.item < items.end && end.item >= items.start
    }

    pub fn was_dragged(&self) -> bool {
        self.was_dragged
    }

    pub fn is_selecting(&self) -> bool {
        self.selecting.is_some()
    }

    /// What's selected, if anything is.
    pub fn text(this: &Entity<Self>, cx: &mut App) -> Option<String> {
        let (said, range) = (this.read(cx).said.clone(), this.read(cx).selected.clone());
        let text = (range.start != range.end).then(|| said.copied(range, cx))?;
        (!text.is_empty()).then_some(text)
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.first = self.selected.start..self.selected.start;
        self.select(self.first.clone(), cx);
    }

    fn select(&mut self, range: Range<Place>, cx: &mut Context<Self>) {
        if range != self.selected {
            self.selected = range;
            cx.notify();
        }
    }

    /// `line` is drawn there: `paragraph`'s a line that can be selected.
    pub fn is_drawn(
        &mut self,
        place: (u64, usize),
        paragraph: Rc<Paragraph>,
        bounds: Bounds<Pixels>,
    ) {
        self.drawn.push(Drawn { item: place.0, line: place.1, paragraph, bounds });
    }

    /// The line nearest to `mouse`: up and down counts first.
    fn nearest(&self, mouse: Point<Pixels>) -> Option<&Drawn> {
        let away = |at: Pixels, from: Pixels, to: Pixels| (from - at).max(at - to).max(px(0.));
        let distance = |one: &Drawn| {
            let Bounds { origin, .. } = one.bounds;
            (
                away(mouse.y, origin.y, one.bounds.bottom()),
                away(mouse.x, origin.x, one.bounds.right()),
            )
        };
        self.drawn.iter().min_by(|a, b| {
            distance(a).partial_cmp(&distance(b)).unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    fn unit_at(&self, mouse: Point<Pixels>, by: Unit) -> Option<Range<Place>> {
        let on = self.nearest(mouse)?;
        let at = on.paragraph.spot_at(mouse).at;
        let text = on.paragraph.text();
        let range = match by {
            Unit::Character => at..at,
            Unit::Word => word_at(text, on.paragraph.character_under(mouse).unwrap_or(at)),
            Unit::Line => 0..text.len(),
        };
        let place = |at| Place { item: on.item, line: on.line, at };
        Some(place(range.start)..place(range.end))
    }

    /// Between two paragraphs it's still on them; beside them it isn't.
    fn is_on_text(&self, mouse: Point<Pixels>) -> bool {
        const NEAR: Pixels = px(6.);
        self.nearest(mouse).is_some_and(|one| {
            mouse.x >= one.bounds.left()
                && mouse.y >= one.bounds.top() - NEAR
                && mouse.y < one.bounds.bottom() + NEAR
        })
    }

    /// The left button on it. An element inside that takes the keyboard when it's pressed has to say so itself.
    pub fn pressed(this: &Entity<Self>, event: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        this.update(cx, |this, _| this.was_dragged = false);
        if !this.read(cx).is_on_text(event.position) {
            return;
        }
        let before = latest(cx).filter(|before| before != this);
        before.into_iter().for_each(|before| before.update(cx, Self::clear));
        cx.set_global(Latest(Some(this.downgrade())));
        this.read(cx).focus.clone().focus(window, cx);
        window.prevent_default();
        this.update(cx, |this, cx| {
            let by = match event.click_count {
                2 => Unit::Word,
                count if count > 2 => Unit::Line,
                _ => Unit::Character,
            };
            this.selecting = Some(by);
            if by == Unit::Character && event.modifiers.shift && this.selected != Range::default() {
                this.go_on(event.position, cx);
            } else if let Some(first) = this.unit_at(event.position, by) {
                this.first = first.clone();
                this.select(first, cx);
            }
        });
    }

    /// Above or below all that's drawn.
    fn outside(&self, mouse: Point<Pixels>) -> Option<Range<Place>> {
        let place = |on: &Drawn, at| Place { item: on.item, line: on.line, at };
        let first = self.drawn.iter().min_by_key(|one| (one.item, one.line))?;
        let last = self.drawn.iter().max_by_key(|one| (one.item, one.line))?;
        let at = if mouse.y < first.bounds.top() {
            place(first, 0)
        } else if mouse.y >= last.bounds.bottom() {
            place(last, last.paragraph.text().len())
        } else {
            return None;
        };
        Some(at..at)
    }

    /// Selects from what was pressed first to `mouse`.
    pub fn go_on(&mut self, mouse: Point<Pixels>, cx: &mut Context<Self>) {
        let by = self.selecting.unwrap_or(Unit::Character);
        let Some(unit) = self.outside(mouse).or_else(|| self.unit_at(mouse, by)) else { return };
        let range = unit.start.min(self.first.start)..unit.end.max(self.first.end);
        self.was_dragged |= range != self.first;
        self.select(range, cx);
    }
}

/// `inside`, where `selection`'s lines are.
pub fn selectable(selection: &Entity<Selection>, inside: AnyElement, cx: &App) -> gpui::Div {
    let (first, then) = (selection.clone(), selection.clone());
    let mouse = canvas(
        // Before what's inside: its lines say where they are as they're placed.
        move |bounds, window, cx| {
            first.update(cx, |this, _| this.drawn.clear());
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        },
        move |_, area, window, _| {
            let this = then.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let is_here = phase == DispatchPhase::Bubble && area.is_hovered(window);
                if is_here && event.button == MouseButton::Left && !window.default_prevented() {
                    Selection::pressed(&this, event, window, cx);
                }
            });
            // Always listening, wherever the mouse goes: a quick click ends before the next frame.
            let this = then.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && this.read(cx).is_selecting() {
                    this.update(cx, |this, cx| this.go_on(event.position, cx));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                let is_end = phase == DispatchPhase::Capture && event.button == MouseButton::Left;
                if is_end && then.update(cx, |this, _| this.selecting.take()).is_some() {
                    keep(&then, cx);
                }
            });
        },
    );
    div()
        .relative()
        .track_focus(&selection.read(cx).focus)
        .child(mouse.absolute().size_full())
        .child(inside)
}
