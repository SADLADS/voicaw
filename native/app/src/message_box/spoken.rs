//! What a screen reader hears of the message box: a text field, with each row as a `TextRun` of AccessKit's. A
//! mention, emoji or attachment is one character of it, which reads as its name.

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{
    A11ySubtreeBuilder, Pixels,
    accesskit::{Node, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection},
};
use unicode_segmentation::UnicodeSegmentation;
use voicaw_client::{
    dates::Dates,
    editor::{Object, Selection},
    segment::words,
};

use super::{MessageBox, look, seen};
use crate::rich_text::{Paragraph, RowPlace, Spot};

/// How long a character may be, which is what AccessKit counts in.
const LONGEST: usize = u8::MAX as usize;

/// A row that was told of: what it's called, and where in the box's text each of its characters starts, and its end.
struct Told {
    id: NodeId,
    starts: Vec<usize>,
}

/// The rows as they were told of last, for what's asked back of them.
#[derive(Clone, Default)]
pub struct Rows(Rc<RefCell<Vec<Told>>>);

impl Rows {
    fn place(&self, position: &TextPosition) -> Option<usize> {
        let rows = self.0.borrow();
        let row = rows.iter().find(|row| row.id == position.node)?;
        row.starts.get(position.character_index).or(row.starts.last()).copied()
    }

    pub fn selection(&self, wanted: &TextSelection) -> Option<Selection> {
        let (anchor, head) = (self.place(&wanted.anchor)?, self.place(&wanted.focus)?);
        Some(Selection { anchor, head })
    }
}

struct Line {
    range: Range<usize>,
    paragraph: Rc<Paragraph>,
    /// What each object in it is called.
    objects: Vec<String>,
}

/// Everything there's to tell, taken before the box is laid out, and told after.
pub struct Spoken {
    text: String,
    lines: Vec<Line>,
    line: usize,
    spot: Spot,
    anchor: usize,
    scale: f32,
    rows: Rows,
}

impl Spoken {
    pub fn new(of: &MessageBox, dates: Dates, scale: f32) -> Self {
        let called = |one: &Object| clip(look::called(one, dates));
        let content = seen(&of.editor, of.field);
        let lines = of.lines.iter().map(|shown| Line {
            range: shown.range.clone(),
            paragraph: shown.paragraph.clone(),
            objects: content.objects(shown.range.clone()).iter().map(called).collect(),
        });
        let (line, spot) = of.cursor_spot();
        let anchor = of.seen_place(of.editor.selection().anchor);
        let (text, rows) = (content.text().to_owned(), of.rows.clone());
        Self { text, lines: lines.collect(), line, spot, anchor, scale, rows }
    }

    pub fn tell(self, to: &mut A11ySubtreeBuilder) {
        let mut told = Vec::new();
        // Windows only lets a program write into a box of several lines if all its text is told of as well.
        let mut all = String::with_capacity(self.text.len());
        let (mut anchor, mut focus) = (None, None);
        for (index, line) in self.lines.iter().enumerate() {
            let mut objects = line.objects.iter();
            let rows = line.paragraph.row_places();
            let last = rows.len().saturating_sub(1);
            let head = (index == self.line).then(|| line.paragraph.row_of(self.spot));
            for (number, row) in rows.into_iter().enumerate() {
                let id = to.synthetic_node_id((index, number));
                let range = line.range.start + row.range.start..line.range.start + row.range.end;
                let ends_line = number == last && index + 1 < self.lines.len();
                let (node, starts) = self.row(&range, &row, ends_line, &mut objects);
                all.push_str(node.value().unwrap_or_default());
                let position = |at| TextPosition {
                    node: id,
                    character_index: starts.partition_point(|start| *start < at),
                };
                if head == Some(number) {
                    focus = Some(position(line.range.start + self.spot.at));
                }
                let is_last = number == last && self.anchor == range.end;
                if range.contains(&self.anchor) || is_last {
                    anchor = Some(position(self.anchor));
                }
                to.push_child(id, node);
                told.push(Told { id, starts });
            }
        }
        // One cursor is one place, though it can be seen at the end of a row or the start of the next.
        if self.anchor == self.lines[self.line].range.start + self.spot.at {
            anchor = focus;
        }
        if let (Some(anchor), Some(focus)) = (anchor, focus) {
            to.parent_node().set_text_selection(TextSelection { anchor, focus });
        }
        to.parent_node().set_value(all);
        *self.rows.0.borrow_mut() = told;
    }

    /// `ends_line`: a line break comes after it, which is told of with it.
    fn row<'a>(
        &self,
        range: &Range<usize>,
        row: &RowPlace,
        ends_line: bool,
        objects: &mut impl Iterator<Item = &'a String>,
    ) -> (Node, Vec<usize>) {
        let text = &self.text[range.clone()];
        let mut value = String::with_capacity(text.len());
        let mut lengths = Vec::with_capacity(text.len());
        let mut starts = Vec::with_capacity(text.len() + 1);
        for (at, letter) in text.grapheme_indices(true) {
            let is_object = letter.starts_with(voicaw_client::editor::OBJECT);
            let said = if is_object { objects.next().map_or("", String::as_str) } else { letter };
            starts.push(range.start + at);
            let from = value.len();
            for c in said.chars() {
                // A letter can have any number of marks on it.
                if value.len() - from + c.len_utf8() <= LONGEST {
                    value.push(c);
                }
            }
            lengths.push(u8::try_from(value.len() - from).unwrap_or(u8::MAX));
        }
        if ends_line {
            value.push('\n');
            lengths.push(1);
            starts.push(range.end);
        }
        let mut node = Node::new(Role::TextRun);
        let word_starts = words(text).into_iter().filter_map(|at| {
            let at = range.start + at;
            // Spaces are part of the word before them.
            let is_word = !self.text[at..].starts_with([' ', '\t']);
            u8::try_from(starts.partition_point(|start| *start < at)).ok().filter(|_| is_word)
        });
        node.set_word_starts(word_starts.collect::<Vec<_>>());
        let scaled = |x: Pixels| f32::from(x) * self.scale;
        let bounds = row.bounds;
        node.set_bounds(Rect {
            x0: scaled(bounds.left()).into(),
            y0: scaled(bounds.top()).into(),
            x1: scaled(bounds.right()).into(),
            y1: scaled(bounds.bottom()).into(),
        });
        node.set_text_direction(TextDirection::LeftToRight);
        if let Some(stops) = &row.stops {
            let at = |index: usize| stops.get(index).or(stops.last()).map_or(0., |x| scaled(*x));
            node.set_character_positions((0..lengths.len()).map(at).collect::<Vec<_>>());
            let width = |index| at(index + 1) - at(index);
            node.set_character_widths((0..lengths.len()).map(width).collect::<Vec<_>>());
        }
        node.set_value(value);
        node.set_character_lengths(lengths);
        if !ends_line {
            starts.push(range.end);
        }
        (node, starts)
    }
}

fn clip(mut name: String) -> String {
    name.truncate(name.floor_char_boundary(LONGEST));
    name
}
