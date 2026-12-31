//! The message box without its window: what's in it, the cursor, editing, undoing, composing with
//! an input method (client/src/editor/MessageEditor.jsx). Places are byte offsets in the text.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use zeroize::Zeroizing;

mod content;
pub mod preview;
pub mod words;

pub use content::{Content, Names, NoNames, OBJECT, Object};

/// The cursor is at `head`; what's between it and `anchor` is selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn at(place: usize) -> Self {
        Self { anchor: place, head: place }
    }

    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Back,
    Forward,
}

/// How far to move or delete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Character,
    Word,
}

#[derive(Debug)]
struct Change {
    at: usize,
    removed: Content,
    inserted: Content,
}

/// What one undo takes back.
#[derive(Debug)]
struct Step {
    changes: Vec<Change>,
    before: Selection,
}

#[derive(Debug, Default)]
struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    /// When the last change was, and where: one soon after it and beside it is undone with it.
    last: Option<(Instant, Range<usize>)>,
}

/// Typing with pauses shorter than this is undone together.
const TOGETHER: Duration = Duration::from_millis(500);
const STEPS_KEPT: usize = 100;

impl History {
    fn add(&mut self, change: Change, before: Selection, joined: Joined) {
        let now = Instant::now();
        let removed = change.at..change.at + change.removed.text().len();
        let joins = self.last.as_ref().is_some_and(|(when, place)| {
            joined == Joined::Always
                || (now.duration_since(*when) < TOGETHER
                    && removed.start <= place.end
                    && removed.end >= place.start)
        });
        self.last = Some((now, change.at..change.at + change.inserted.text().len()));
        self.undone.clear();
        match self.done.last_mut() {
            Some(step) if joins => step.changes.push(change),
            _ => {
                if self.done.len() == STEPS_KEPT {
                    self.done.remove(0);
                }
                self.done.push(Step { changes: vec![change], before });
            }
        }
    }
}

/// What's in a form isn't a message: its text stays as it was typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Line,
    /// One line too, but it goes on under itself if it's long.
    Wrapped,
    Lines,
    /// A password: never copied or undone, one word whatever's in it, and wiped from memory.
    Secret,
}

/// No password is longer. A longer one leaves copies behind in memory.
const SECRET_ROOM: usize = 1024;

#[derive(Debug, Default)]
pub struct Editor {
    content: Content,
    selection: Selection,
    /// What an input method is still composing: not final yet.
    composing: Option<Range<usize>>,
    history: History,
    /// The longest message, in UTF-16 units as the server counts.
    max_length: Option<usize>,
    /// None: a message.
    field: Option<Field>,
    /// Only to be read and copied.
    is_fixed: bool,
}

impl Editor {
    pub fn new(max_length: Option<usize>) -> Self {
        Self { max_length, ..Self::default() }
    }

    /// With a message in it already (a draft, or one being edited), the cursor at its end.
    pub fn with(message: &str, max_length: Option<usize>, names: &dyn Names) -> Self {
        let content = Content::parse(message, names);
        let selection = Selection::at(content.text().len());
        Self { content, selection, max_length, ..Self::default() }
    }

    /// Of a form, with `text` in it, the cursor at its end.
    pub fn field(field: Field, text: &str, max_length: Option<usize>) -> Self {
        let content = if field == Field::Secret {
            Content::with_room(SECRET_ROOM)
        } else {
            Content::default()
        };
        let mut this = Self { content, max_length, field: Some(field), ..Self::default() };
        this.type_text(text);
        this.history = History::default();
        this
    }

    /// What it says can only be read and copied from now on, until this says something else.
    pub fn fix(&mut self, text: &str) {
        let field = self.field.unwrap_or(Field::Line);
        *self = Self { is_fixed: true, ..Self::field(field, text, None) };
    }

    pub fn is_fixed(&self) -> bool {
        self.is_fixed
    }

    /// A form's done with it: empty, and nothing brings back what was in it. Not for a message.
    pub fn clear_field(&mut self) {
        if let Some(field) = self.field {
            *self = Self::field(field, "", self.max_length);
        }
    }

    /// What's typed or pasted here, as it goes in, in place of `range`.
    fn plain(&self, range: &Range<usize>, text: &str) -> Content {
        let mut content = match self.field {
            Some(Field::Line | Field::Secret) => {
                Content::plain(&Zeroizing::new(text.replace(['\r', '\n'], "")))
            }
            // Breaks beside each other are one space.
            Some(Field::Wrapped) => {
                let is_break = |c: char| matches!(c, '\r' | '\n');
                let mut said = String::with_capacity(text.len());
                let mut after_break = false;
                for c in text.chars() {
                    if !is_break(c) {
                        said.push(c);
                    } else if !after_break {
                        said.push(' ');
                    }
                    after_break = is_break(c);
                }
                Content::plain(&said)
            }
            _ => Content::plain(text),
        };
        // A field takes as much as fits; a message that would be too long is refused.
        if let (Some(_), Some(max)) = (self.field, self.max_length) {
            let kept = length(&self.content) - length(&self.content.slice(range.clone()));
            let fits = from_utf16(content.text(), max.saturating_sub(kept));
            content = content.slice(0..fits);
        }
        content
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn text(&self) -> &str {
        self.content.text()
    }

    pub fn message(&self) -> String {
        self.content.message()
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn composing(&self) -> Option<Range<usize>> {
        self.composing.clone()
    }

    // ---- changing it

    /// False if it would make the message too long (making a too long one shorter is fine).
    fn change(
        &mut self,
        range: Range<usize>,
        with: &Content,
        limit: Limit,
        joined: Joined,
    ) -> bool {
        if range.is_empty() && with.is_empty() {
            return true;
        }
        if self.is_fixed {
            return false;
        }
        let before = self.selection;
        let old_length = self.max_length.map(|_| length(&self.content));
        let removed = self.content.replace(range.clone(), with);
        if self.field == Some(Field::Secret) {
            self.selection = Selection::at(range.start + with.text().len());
            return true;
        }
        if let (Limit::Kept, Some(max), Some(old)) = (limit, self.max_length, old_length) {
            let new = length(&self.content);
            if new > max && new > old {
                self.content.replace(range.start..range.start + with.text().len(), &removed);
                return false;
            }
        }
        self.selection = Selection::at(range.start + with.text().len());
        let change = Change { at: range.start, removed, inserted: with.clone() };
        self.history.add(change, before, joined);
        true
    }

    /// Puts `content` where the cursor is, in place of what's selected.
    pub fn insert(&mut self, content: &Content) {
        self.replace(self.selection.range(), content);
    }

    pub fn replace(&mut self, range: Range<usize>, with: &Content) {
        self.composing = None;
        if self.change(range, with, Limit::Kept, Joined::IfSoon) {
            self.finish_times();
        }
    }

    /// Typed text.
    pub fn type_text(&mut self, text: &str) {
        self.insert(&self.plain(&self.selection.range(), text));
    }

    /// Pasted text, whose mentions and the like become what they stand for. `cleaned`: the same
    /// with tracking taken out of its links; swapped in as a step of its own, so undoing gives the
    /// link back as it was pasted.
    pub fn paste(&mut self, text: &str, cleaned: &str, names: &dyn Names) {
        self.end_step();
        if self.field.is_some() {
            self.type_text(text);
            return self.end_step();
        }
        let start = self.selection.range().start;
        let pasted = Content::parse(text, names);
        self.insert(&pasted);
        if cleaned != text && self.selection.head == start + pasted.text().len() {
            self.end_step();
            self.replace(start..self.selection.head, &Content::parse(cleaned, names));
        }
        self.end_step();
    }

    /// Attachments may make the message too long: that's checked when sending.
    pub fn insert_attachments(&mut self, attachments: impl IntoIterator<Item = (u64, String)>) {
        let mut all = Content::default();
        for (id, name) in attachments {
            if !all.is_empty() {
                all.push(&Content::plain(" "));
            }
            all.push(&Object::Attachment { id, name }.into());
        }
        self.change(self.selection.range(), &all, Limit::Ignored, Joined::IfSoon);
    }

    pub fn remove_attachment(&mut self, wanted: u64) {
        let places: Vec<_> = self
            .content
            .placed_objects()
            .filter(|(_, object)| matches!(object, Object::Attachment { id, .. } if *id == wanted))
            .map(|(at, _)| at)
            .collect();
        for at in places.into_iter().rev() {
            let selection = self.selection;
            let gone = OBJECT.len_utf8();
            self.change(at..at + gone, &Content::default(), Limit::Ignored, Joined::IfSoon);
            let moved = |place: usize| if place > at { place - gone } else { place };
            self.selection =
                Selection { anchor: moved(selection.anchor), head: moved(selection.head) };
        }
    }

    /// Replaces the last `length` bytes before the cursor (an "@na" being completed), at most to
    /// the start of its line.
    pub fn complete(&mut self, length: usize, content: &Content) {
        let end = self.selection.range().start;
        let start = end - length.min(self.before_cursor().len());
        self.replace(start..end, content);
    }

    /// The whole message, with the cursor at its end.
    pub fn set(&mut self, message: &str, names: &dyn Names) {
        self.composing = None;
        self.end_step();
        self.change(
            0..self.text().len(),
            &Content::parse(message, names),
            Limit::Ignored,
            Joined::IfSoon,
        );
        self.end_step();
    }

    pub fn delete(&mut self, direction: Direction, by: By) {
        let range = match (self.selection.is_empty(), by) {
            (false, _) => self.selection.range(),
            (true, By::Character) => self.character_beside(direction),
            (true, By::Word) => self.word_beside(direction),
        };
        self.replace(range, &Content::default());
    }

    fn character_beside(&self, direction: Direction) -> Range<usize> {
        let at = self.selection.head;
        match direction {
            Direction::Back => words::before_backspace(self.text(), at)..at,
            Direction::Forward => at..words::next_character(self.text(), at),
        }
    }

    fn word_beside(&self, direction: Direction) -> Range<usize> {
        let at = self.selection.head;
        let line = self.line_at(at);
        let text = self.text();
        let range = match direction {
            // How long its words are is nobody's business.
            Direction::Back if self.field == Some(Field::Secret) => 0..at,
            Direction::Forward if self.field == Some(Field::Secret) => at..text.len(),
            Direction::Back => at - words::word_length(text[line.start..at].chars().rev())..at,
            Direction::Forward => at..at + words::word_length(text[at..line.end].chars()),
        };
        // At the edge of a line, joins it to the next.
        if range.is_empty() { self.character_beside(direction) } else { range }
    }

    /// Times typed out in full (`<t:1766534400:R>`) become what they stand for.
    fn finish_times(&mut self) {
        if self.field.is_some() {
            return;
        }
        while let Some((range, time)) = typed_time(self.text()) {
            let Selection { anchor, head } = self.selection;
            let shorter = range.len() - time.text().len();
            self.change(range.clone(), &time, Limit::Ignored, Joined::Always);
            let moved = |place: usize| {
                if place >= range.end { place - shorter } else { place.min(range.start) }
            };
            self.selection = Selection { anchor: moved(anchor), head: moved(head) };
        }
    }

    // ---- undoing

    /// What comes next is undone apart from what came before.
    pub fn end_step(&mut self) {
        self.history.last = None;
    }

    pub fn undo(&mut self) {
        let Some(step) = self.history.done.pop() else {
            return;
        };
        for change in step.changes.iter().rev() {
            self.content
                .replace(change.at..change.at + change.inserted.text().len(), &change.removed);
        }
        self.selection = step.before;
        self.history.undone.push(step);
        self.composing = None;
        self.end_step();
    }

    pub fn redo(&mut self) {
        let Some(step) = self.history.undone.pop() else {
            return;
        };
        for change in &step.changes {
            self.content
                .replace(change.at..change.at + change.removed.text().len(), &change.inserted);
            self.selection = Selection::at(change.at + change.inserted.text().len());
        }
        self.history.done.push(step);
        self.composing = None;
        self.end_step();
    }

    // ---- an input method composing (Japanese, dead keys...)

    /// All of one composition is one step, however long it takes.
    fn joined(&self) -> Joined {
        if self.composing.is_some() { Joined::Always } else { Joined::IfSoon }
    }

    /// Shows what's composed so far in place of `range` (else what was being composed, else what's
    /// selected), with `selected` of it selected.
    pub fn compose(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) {
        let range = range.or(self.composing.clone()).unwrap_or(self.selection.range());
        if self.composing.is_none() {
            self.end_step();
        }
        let text = self.plain(&range, text);
        let start = range.start;
        if !self.change(range, &text, Limit::Kept, self.joined()) {
            return;
        }
        let length = text.text().len();
        self.composing = (length > 0).then_some(start..start + length);
        if let Some(selected) = selected {
            let inside = |place: usize| start + text.text().floor_char_boundary(place);
            self.selection =
                Selection { anchor: inside(selected.start), head: inside(selected.end) };
        }
    }

    /// The final text for what was being composed (or typed: input methods send both this way).
    pub fn commit(&mut self, range: Option<Range<usize>>, text: &str) {
        let range = range.or(self.composing.clone()).unwrap_or(self.selection.range());
        let text = self.plain(&range, text);
        let done = self.change(range, &text, Limit::Kept, self.joined());
        self.composing = None;
        if done {
            self.finish_times();
        }
    }

    /// What's composed so far stays as it is.
    pub fn stop_composing(&mut self) {
        if self.composing.take().is_some() {
            self.finish_times();
        }
    }

    // ---- the cursor

    pub fn select(&mut self, selection: Selection) {
        let place = |at: usize| self.text().floor_char_boundary(at);
        self.selection = Selection { anchor: place(selection.anchor), head: place(selection.head) };
    }

    /// Moves the cursor to `place`, selecting up to it if `extend`.
    pub fn move_to(&mut self, place: usize, extend: bool) {
        let anchor = if extend { self.selection.anchor } else { place };
        self.select(Selection { anchor, head: place });
    }

    pub fn move_by(&mut self, direction: Direction, by: By, extend: bool) {
        let head = self.selection.head;
        let place = match (direction, by) {
            // Out of a selection, to its edge.
            (Direction::Back, By::Character) if !extend && !self.selection.is_empty() => {
                self.selection.range().start
            }
            (Direction::Forward, By::Character) if !extend && !self.selection.is_empty() => {
                self.selection.range().end
            }
            (Direction::Back, By::Character) => words::previous_character(self.text(), head),
            (Direction::Forward, By::Character) => words::next_character(self.text(), head),
            (Direction::Back, By::Word) if self.field == Some(Field::Secret) => 0,
            (Direction::Forward, By::Word) if self.field == Some(Field::Secret) => {
                self.text().len()
            }
            (Direction::Back, By::Word) => {
                let line = self.line_at(head);
                if head == line.start {
                    // Over the end of the line before.
                    head.saturating_sub(1)
                } else {
                    line.start + words::previous_word(&self.text()[line.clone()], head - line.start)
                }
            }
            (Direction::Forward, By::Word) => {
                let line = self.line_at(head);
                if head == line.end {
                    (head + 1).min(self.text().len())
                } else {
                    line.start + words::next_word(&self.text()[line.clone()], head - line.start)
                }
            }
        };
        self.move_to(place, extend);
    }

    pub fn select_all(&mut self) {
        self.selection = Selection { anchor: 0, head: self.text().len() };
    }

    /// The line `place` is on, without its end.
    pub fn line_at(&self, place: usize) -> Range<usize> {
        let text = self.text();
        let start = text[..place].rfind('\n').map_or(0, |at| at + 1);
        start..text[place..].find('\n').map_or(text.len(), |at| place + at)
    }

    /// The cursor's line up to the cursor, with `OBJECT` for what isn't text: what suggestions
    /// go by.
    pub fn before_cursor(&self) -> &str {
        let end = self.selection.range().start;
        &self.text()[self.line_at(end).start..end]
    }

    // ---- the clipboard

    /// What's selected as message text, so pasting it back gives its emoji and mentions again.
    pub fn copy(&self) -> Option<String> {
        let copies = !self.selection.is_empty() && self.field != Some(Field::Secret);
        copies.then(|| self.content.slice(self.selection.range()).message())
    }

    /// What's selected goes to `place`, or a copy of it, and is selected there: one step to undo.
    pub fn drag_to(&mut self, place: usize, copies: bool) {
        let range = self.selection.range();
        let stays = !copies && (range.start..=range.end).contains(&place);
        if range.is_empty() || stays || self.is_fixed || self.field == Some(Field::Secret) {
            return;
        }
        self.stop_composing();
        self.end_step();
        let dragged = self.content.slice(range.clone());
        let mut at = place;
        // As long as it was, a too long message can still be put in order.
        let mut limit = Limit::Kept;
        if !copies {
            limit = Limit::Ignored;
            at -= if place > range.start { range.len() } else { 0 };
            self.change(range, &Content::default(), limit, Joined::IfSoon);
        }
        if self.change(at..at, &dragged, limit, Joined::Always) {
            self.selection = Selection { anchor: at, head: at + dragged.text().len() };
            self.finish_times();
        }
        self.end_step();
    }

    pub fn cut(&mut self) -> Option<String> {
        let text = self.copy().filter(|_| !self.is_fixed)?;
        self.end_step();
        self.insert(&Content::default());
        self.end_step();
        Some(text)
    }
}

/// Whether a change may make the message too long.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Limit {
    Kept,
    Ignored,
}

/// Whether a change is undone with the one before it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Joined {
    IfSoon,
    Always,
}

fn length(content: &Content) -> usize {
    content.message().encode_utf16().count()
}

/// The first time written out in full.
fn typed_time(text: &str) -> Option<(Range<usize>, Content)> {
    text.match_indices("<t:").find_map(|(start, _)| {
        let end = start + text[start..].find('>')? + 1;
        let content = Content::parse(&text[start..end], &NoNames);
        (content.text().len() == OBJECT.len_utf8()).then_some((start..end, content))
    })
}

/// A place in `text` as windowing systems count them, and back (inside a character: its start).
pub fn to_utf16(text: &str, place: usize) -> usize {
    text[..place].encode_utf16().count()
}

pub fn from_utf16(text: &str, units: usize) -> usize {
    let mut left = units;
    text.char_indices()
        .find(|(_, c)| {
            let inside = left < c.len_utf16();
            left = left.saturating_sub(c.len_utf16());
            inside
        })
        .map_or(text.len(), |(at, _)| at)
}

#[cfg(test)]
mod tests;
