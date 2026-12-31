//! The list of a chat's messages: which are there, where it's scrolled to, and selecting over them. What's in it is given
//! by whoever has the chat.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyView, App, Bounds, Context, Entity, EventEmitter, Pixels, Render, SharedString, WeakEntity,
    Window, canvas, div, prelude::*, px,
};
use jiff::tz::TimeZone;
use voicaw_client::chat::{
    Display, Id, Message, Row, Step, Timeline, rows, steps, with_changes, with_private,
};
use voicaw_client::dates::Dates;
use voicaw_client::i18n::Language;

use super::row::{Beside, MessageRow};
use crate::column::{Column, column};
use crate::known::{Known, hides};
use crate::look::Looks;
use crate::message_text::{Pressed, Target};
use crate::scroll::{Bar, Scrolled, around};
use crate::selecting::{Place, Said, Selection, selectable};

/// Above the first, and under the last with who's typing over it.
pub(super) const ROOM: (Pixels, Pixels) = (px(16.), px(12. + 18.));
/// Older ones are asked for this many of what's seen before they're needed.
const NEAR: f32 = 1.5;
/// What isn't near what's seen is made again when it is.
const KEPT: usize = 200;
/// The first one's number, so that there's room for older ones before it.
const FIRST: u64 = 1 << 32;

pub enum Event {
    /// Older ones are wanted soon. Told once, until it's given others.
    NearsStart,
    /// Likewise newer ones, where there are some.
    NearsEnd,
    /// Of this message.
    Pressed(Arc<Message>, Target),
}

/// What all of them are as high as they are by.
type Looking = (Display, Dates, Language);

pub struct MessageList {
    known: Rc<dyn Known>,
    /// Above the first of all, once that's here.
    start: Option<AnyView>,
    rows: Vec<Row>,
    /// Of those that were seen lately.
    views: Vec<Option<Entity<MessageRow>>>,
    /// What the first one is in the selection.
    first: u64,
    column: Column,
    /// The numbers of those that are drawn.
    drawn: Range<u64>,
    selection: Entity<Selection>,
    has_more: bool,
    /// Older ones were asked for.
    is_asked: bool,
    has_newer: bool,
    /// And newer ones.
    is_newer_asked: bool,
    looking: Option<Looking>,
    around: Beside,
    /// The one that's being edited, and in what.
    editing: Option<(i64, AnyView)>,
    /// Since when the mouse is held past an edge.
    past: Option<Instant>,
}

impl EventEmitter<Event> for MessageList {}

impl MessageList {
    pub fn new(known: Rc<dyn Known>, cx: &mut Context<Self>) -> Self {
        let selection = Selection::new(Rc::new(Whole(cx.weak_entity())), cx);
        Self {
            known,
            start: None,
            rows: Vec::new(),
            views: Vec::new(),
            first: FIRST,
            column: Column::new(ROOM),
            drawn: 0..0,
            selection,
            has_more: false,
            is_asked: false,
            has_newer: false,
            is_newer_asked: false,
            looking: None,
            around: Beside::default(),
            editing: None,
            past: None,
        }
    }

    pub fn set_start(&mut self, start: AnyView, cx: &mut Context<Self>) {
        self.start = Some(start);
        self.column.all_changed();
        cx.notify();
    }

    /// What the chat has now. What stays doesn't move.
    /// `unsent`: what couldn't be sent, for its end. `changes`: who came and went. `new_from`: what's new starts there.
    pub fn set(
        &mut self,
        timeline: &Timeline,
        unsent: &[Arc<Message>],
        changes: &[Arc<Message>],
        new_from: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let mut all = with_changes(timeline.messages(), changes, timeline.has_more);
        if !timeline.private().is_empty() {
            all = with_private(&all, timeline.private());
        }
        all.extend_from_slice(unsent);
        let mut new = rows(
            &all,
            |message| timeline.is_misplaced(message),
            timeline.has_more,
            new_from,
            &TimeZone::system(),
        );
        self.set_apart(&mut new);
        let had_more = std::mem::replace(&mut self.has_more, timeline.has_more);
        self.is_asked = false;
        (self.has_newer, self.is_newer_asked) = (timeline.has_newer(), false);
        // Its end isn't the chat's.
        self.column.set_follows(!self.has_newer);
        for step in steps(&self.rows, &new) {
            match step {
                Step::Swap(old, count) => self.swap(old, count, cx),
                Step::Changed(at) => self.change(at, &new[at], cx),
            }
        }
        if had_more != self.has_more && self.start.is_some() && !new.is_empty() {
            self.column.changed(0);
        }
        self.rows = new;
        cx.notify();
    }

    /// What those say who're blocked is hidden, each on its own.
    fn set_apart(&self, rows: &mut [Row]) {
        for at in 0..rows.len() {
            if hides(&rows[at].message, &*self.known) {
                rows[at].goes_on = false;
                if let Some(above) = at.checked_sub(1) {
                    rows[above].is_followed = false;
                }
            }
        }
    }

    /// Nothing came: they may be asked for again.
    pub fn did_not_come(&mut self, cx: &mut Context<Self>) {
        (self.is_asked, self.is_newer_asked) = (false, false);
        cx.notify();
    }

    /// To the newest one, to stay there.
    pub fn to_end(&mut self, cx: &mut Context<Self>) {
        self.column.to_end();
        cx.notify();
    }

    /// Brings somebody to a message, if it's here.
    pub fn show(&mut self, message: i64, cx: &mut Context<Self>) -> bool {
        let is_it = |row: &Row| row.message.id == Id::Stored(message);
        let Some(at) = self.rows.iter().position(is_it) else { return false };
        self.column.show(at);
        self.view(at, cx).update(cx, |view, cx| view.light(cx));
        cx.notify();
        true
    }

    /// Shows which one's being answered.
    pub fn set_answered(&mut self, message: Option<i64>, cx: &mut Context<Self>) {
        self.set_beside(Beside { answered: message, ..self.around.clone() }, cx);
    }

    /// Shows whose menu is open.
    pub fn set_menu(&mut self, message: Option<Id>, cx: &mut Context<Self>) {
        self.set_beside(Beside { menu: message, ..self.around.clone() }, cx);
    }

    /// That message's. Another one's may be open by now.
    pub fn menu_closed(&mut self, message: &Id, cx: &mut Context<Self>) {
        if self.around.menu.as_ref() == Some(message) {
            self.set_menu(None, cx);
        }
    }

    /// Shows which one an emoji's picked for.
    pub fn set_reacting(&mut self, message: Option<Id>, cx: &mut Context<Self>) {
        self.set_beside(Beside { reacting: message, ..self.around.clone() }, cx);
    }

    /// Nothing can be done with them while only what's kept is shown.
    pub fn set_can_write(&mut self, can_write: bool, cx: &mut Context<Self>) {
        self.set_beside(Beside { can_write, is_kept: !can_write, ..self.around.clone() }, cx);
    }

    /// Nothing new can be written there.
    pub fn set_closed(&mut self, is_closed: bool, cx: &mut Context<Self>) {
        self.set_beside(Beside { is_closed, ..self.around.clone() }, cx);
    }

    /// Somebody's called something else, or looks different.
    pub fn faces_changed(&mut self, cx: &mut Context<Self>) {
        for view in self.views.iter().flatten() {
            view.update(cx, |view, cx| view.faces_changed(cx));
        }
        self.column.all_changed();
        cx.notify();
    }

    fn set_beside(&mut self, around: Beside, cx: &mut Context<Self>) {
        if self.around == around {
            return;
        }
        self.around = around;
        for view in self.views.iter().flatten() {
            view.update(cx, |view, cx| view.set_beside(&self.around, cx));
        }
        cx.notify();
    }

    /// What was asked of a poll was done, or why it wasn't.
    pub fn poll_done(
        &mut self,
        message: i64,
        done: &Result<(), SharedString>,
        cx: &mut Context<Self>,
    ) {
        for view in self.views.iter().flatten() {
            if view.read(cx).message().id.stored() == Some(message) {
                view.update(cx, |view, cx| view.poll_done(done, cx));
            }
        }
    }

    /// A bot answered what was pressed under its message, or why it didn't.
    pub fn bot_answered(
        &mut self,
        message: i64,
        done: &Result<(), SharedString>,
        cx: &mut Context<Self>,
    ) {
        for view in self.views.iter().flatten() {
            if view.read(cx).message().id.number() == Some(message) {
                view.update(cx, |view, cx| view.bot_answered(done, cx));
            }
        }
    }

    /// Shows a message as being edited, in this.
    pub fn set_editing(&mut self, editing: Option<(i64, AnyView)>, cx: &mut Context<Self>) {
        self.editing = editing;
        for view in self.views.iter().flatten() {
            view.update(cx, |view, cx| view.set_editing(self.editing.as_ref(), cx));
        }
        cx.notify();
    }

    pub fn is_at_end(&self) -> bool {
        self.column.is_at_end()
    }

    fn number(&self, at: usize) -> u64 {
        self.first + at as u64
    }

    fn swap(&mut self, old: Range<usize>, count: usize, cx: &mut Context<Self>) {
        let is_above = old.start == 0 && old.end < self.views.len();
        // Those after it get other numbers, unless it's them that keep theirs.
        let touched =
            self.number(old.start)..if is_above { self.number(old.end) } else { u64::MAX };
        self.let_go_of(touched, cx);
        self.column.splice(old.clone(), count);
        self.views.splice(old.clone(), std::iter::repeat_n(None, count));
        if is_above {
            self.first = self.first + old.len() as u64 - count as u64;
        }
        for at in old.start + count..self.views.len() {
            self.number_view(at, cx);
        }
    }

    fn number_view(&self, at: usize, cx: &mut Context<Self>) {
        if let Some(view) = &self.views[at] {
            view.update(cx, |view, cx| view.selectable(&self.selection, self.number(at), cx));
        }
    }

    fn change(&mut self, at: usize, row: &Row, cx: &mut Context<Self>) {
        self.column.changed(at);
        let is_other = match &self.views[at] {
            Some(view) => view.update(cx, |view, cx| view.set(row.clone(), cx)),
            None => true,
        };
        if is_other {
            self.let_go_of(self.number(at)..self.number(at) + 1, cx);
        }
    }

    /// What was selected of them isn't there any more.
    fn let_go_of(&self, items: Range<u64>, cx: &mut Context<Self>) {
        self.selection.update(cx, |selection, cx| {
            if selection.is_in(items) {
                selection.clear(cx);
            }
        });
    }

    fn view(&mut self, at: usize, cx: &mut Context<Self>) -> Entity<MessageRow> {
        if let Some(view) = &self.views[at] {
            return view.clone();
        }
        let (row, known) = (self.rows[at].clone(), self.known.clone());
        let view = cx.new(|cx| MessageRow::new(row, known, cx));
        cx.subscribe(&view, |_, view, Pressed(target), cx| {
            let message = view.read(cx).message().clone();
            cx.emit(Event::Pressed(message, target.clone()));
        })
        .detach();
        view.update(cx, |view, cx| {
            view.set_beside(&self.around, cx);
            view.set_editing(self.editing.as_ref(), cx);
        });
        self.views[at] = Some(view.clone());
        self.number_view(at, cx);
        view
    }

    /// Laid out: what's to be done about where it is now.
    fn placed(&mut self, bounds: Bounds<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let reach = self.column.reach(cx);
        if self.has_more && !self.is_asked && reach.at < reach.seen * NEAR {
            self.is_asked = true;
            cx.emit(Event::NearsStart);
        }
        let below = reach.furthest - reach.at;
        if self.has_newer && !self.is_newer_asked && below < reach.seen * NEAR {
            self.is_newer_asked = true;
            cx.emit(Event::NearsEnd);
        }
        let drawn = self.column.drawn();
        let now = self.number(drawn.start)..self.number(drawn.end);
        for number in std::mem::replace(&mut self.drawn, now.clone()) {
            let at = number.checked_sub(self.first).map(|at| at as usize);
            let view = at.and_then(|at| self.views.get(at)?.clone());
            if let Some(view) = view.filter(|_| !now.contains(&number)) {
                view.update(cx, |view, cx| view.out_of_sight(cx));
            }
        }
        let near = drawn.start.saturating_sub(KEPT)..drawn.end + KEPT;
        for (at, view) in self.views.iter_mut().enumerate() {
            // One with something opened in it stays that way.
            let is_far = |view: &Entity<MessageRow>| !view.read(cx).is_opened(cx);
            if !near.contains(&at) && view.as_ref().is_some_and(is_far) {
                *view = None;
            }
        }
        self.select_past(bounds, window, cx);
    }

    /// While something's selected with the mouse past an edge, it goes on that way: further is faster.
    fn select_past(&mut self, bounds: Bounds<Pixels>, window: &Window, cx: &mut Context<Self>) {
        const SPEED: f32 = 15.;
        const LONGEST: Duration = Duration::from_millis(50);
        let mouse = window.mouse_position();
        let by = if mouse.y < bounds.top() {
            mouse.y - bounds.top()
        } else {
            (mouse.y - bounds.bottom()).max(px(0.))
        };
        if by == px(0.) || !self.selection.read(cx).is_selecting() {
            self.past = None;
            return;
        }
        let now = Instant::now();
        let took = self.past.replace(now).map_or(Duration::ZERO, |last| now - last).min(LONGEST);
        self.selection.update(cx, |selection, cx| selection.go_on(mouse, cx));
        self.column.scroll_by(by * SPEED * took.as_secs_f32(), cx);
        window.request_animation_frame();
    }
}

/// All of it, whether it's drawn or not.
struct Whole(WeakEntity<MessageList>);

impl Said for Whole {
    fn copied(&self, range: Range<Place>, cx: &mut App) -> String {
        let mut text = String::new();
        let (start, end) = (range.start, range.end);
        let _ = self.0.update(cx, |list, cx| {
            for at in 0..list.rows.len() {
                let item = list.number(at);
                if item < start.item || item > end.item {
                    continue;
                }
                let is_first = item == start.item;
                let from = if is_first { (start.line, start.at) } else { (0, 0) };
                let to = (item == end.item).then_some((end.line, end.at));
                let view = list.view(at, cx);
                view.update(cx, |view, cx| view.copy((from, to), is_first, &mut text, cx));
            }
        });
        text
    }

    fn all(&self, cx: &mut App) -> Option<Range<Place>> {
        let all = self.0.update(cx, |list, cx| {
            let last = list.rows.len().checked_sub(1)?;
            let (line, at) = list.view(last, cx).update(cx, |view, cx| view.end(cx));
            let first = Place { item: list.first, ..Place::default() };
            Some(first..Place { item: list.number(last), line, at })
        });
        all.ok().flatten()
    }
}

impl Render for MessageList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let looking = (cx.settings().messages, cx.dates(), cx.language());
        if self.looking.replace(looking) != Some(looking) {
            self.column.all_changed();
        }
        let (this, placed) = (cx.entity(), cx.entity());
        let start = self.start.clone().filter(|_| !self.has_more);
        let messages = column(&self.column, move |at, _, cx| {
            let view = this.update(cx, |this, cx| this.view(at, cx));
            let start = start.clone().filter(|_| at == 0);
            div().w_full().children(start).child(view).into_any_element()
        });
        let after = canvas(
            move |bounds, window, cx| placed.update(cx, |this, cx| this.placed(bounds, window, cx)),
            |_, (), _, _| {},
        );
        let inside = div().size_full().child(messages).child(after.absolute().inset_0());
        let inside = selectable(&self.selection, inside.into_any_element(), cx).h_full();
        around("messages", &self.column, Bar::Page, inside, window, cx).size_full()
    }
}
