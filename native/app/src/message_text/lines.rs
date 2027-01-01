//! A message's lines from top to bottom, for selecting: what's copied of each, and what of it can't be.

use std::ops::Range;
use std::rc::Rc;

use gpui::{Context, Entity};
use voicaw_client::editor::OBJECT;

use super::preview::Ready;
use super::words::{Target, Words};
use super::{Made, MessageText};
use crate::look::Looks;
use crate::rich_text::{Paragraph, RichText, Selectable, Selected};
use crate::selecting::Selection;
use crate::ui::colour;

pub struct Line {
    paragraph: Rc<Paragraph>,
    /// What's copied for what isn't text in it.
    objects: Vec<String>,
    spoken: Vec<String>,
    /// Spoilers that weren't opened.
    hidden: Vec<Range<usize>>,
    /// How many lines on the next one is, as today's app copies it.
    after: usize,
}

/// Where a line is in a message.
pub type Spot = (usize, usize);

pub fn lines(blocks: &[Made]) -> Vec<Line> {
    let mut lines = Vec::new();
    add(blocks, false, &mut lines);
    lines
}

fn add(blocks: &[Made], is_item: bool, lines: &mut Vec<Line>) {
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Made::Lines { rows, heading, is_joined, .. } => {
                let rows = rows.iter().filter(|row| row.alone.is_none() || row.is_any());
                lines.extend(rows.map(|row| Line {
                    paragraph: row.paragraph.clone(),
                    objects: row.objects_copied(),
                    spoken: row.objects_spoken(),
                    hidden: hidden(row),
                    after: 1,
                }));
                let next = blocks.get(index + 1);
                let is_followed = matches!(next, Some(Made::Lines { heading: None, .. }));
                let is_apart = heading.is_none() && !is_joined && (!is_item || is_followed);
                if let Some(last) = lines.last_mut().filter(|_| is_apart) {
                    last.after = 2;
                }
            }
            Made::Head(row) | Made::Result(row, _) => lines.push(Line {
                paragraph: row.paragraph.clone(),
                objects: row.objects_copied(),
                spoken: row.objects_spoken(),
                hidden: Vec::new(),
                after: 1,
            }),
            Made::Blank(row) => lines.push(Line {
                paragraph: row.paragraph.clone(),
                objects: Vec::new(),
                spoken: Vec::new(),
                hidden: Vec::new(),
                after: 0,
            }),
            Made::Quote(inside) | Made::Forward(inside) | Made::Card(inside, _) => {
                add(inside, false, lines);
            }
            Made::Preview(Ready::Card { words, .. }) => add(words, false, lines),
            Made::Panel(panel) => {
                let all = panel.parts.iter().flat_map(|part| part.blocks());
                all.for_each(|blocks| add(blocks, false, lines));
            }
            Made::Preview(Ready::Alone(..))
            | Made::Enclosed(_)
            | Made::Instead(_)
            | Made::Parts(_) => {}
            Made::List { items, .. } => items.iter().for_each(|item| add(item, true, lines)),
            Made::Code(_, code, _) => lines.extend(code.iter().map(|line| Line {
                paragraph: line.clone(),
                objects: Vec::new(),
                spoken: Vec::new(),
                hidden: Vec::new(),
                after: 1,
            })),
        }
    }
}

fn hidden(row: &Words) -> Vec<Range<usize>> {
    let targets = row.targets.iter();
    targets
        .filter(|(_, target)| matches!(target, Target::Spoiler(_)))
        .map(|(range, _)| range.clone())
        .collect()
}

impl Line {
    /// What a screen reader says of it. `hidden`: what a spoiler that wasn't opened is called.
    pub fn spoken(&self, range: Range<usize>, hidden: &str) -> String {
        let mut text = String::new();
        let mut at = range.start;
        for spoiler in self.hidden.iter().filter(|it| it.start < range.end && it.end > range.start)
        {
            self.write(at..spoiler.start, &self.spoken, &mut text);
            if at < spoiler.start || at == range.start {
                text.push_str(hidden);
            }
            at = spoiler.end;
        }
        self.write(at..range.end.max(at), &self.spoken, &mut text);
        text
    }

    pub fn length(&self) -> usize {
        self.paragraph.text().len()
    }

    fn copy(&self, range: Range<usize>, to: &mut String) {
        self.write(range, &self.objects, to);
    }

    fn write(&self, range: Range<usize>, objects: &[String], to: &mut String) {
        let mut objects = objects.iter();
        for (at, c) in self.paragraph.text().char_indices() {
            let object = if c == OBJECT { objects.next() } else { None };
            if !range.contains(&at) || self.hidden.iter().any(|hidden| hidden.contains(&at)) {
                continue;
            }
            match object {
                Some(object) if object == " " && to.ends_with([' ', '\n']) => {}
                Some(object) => to.push_str(object),
                None => to.push(c),
            }
        }
    }

    /// Those parts of `range` that can be selected.
    fn shown(&self, range: Range<usize>) -> Vec<Range<usize>> {
        let (mut from, mut parts) = (range.start, Vec::new());
        for hidden in &self.hidden {
            if hidden.start > from && from < range.end {
                parts.push(from..hidden.start.min(range.end));
            }
            from = from.max(hidden.end);
        }
        if from < range.end || parts.is_empty() {
            parts.push(from.min(range.end)..range.end);
        }
        parts
    }
}

impl MessageText {
    /// Its text can be selected, as `item` in what `selection` is of.
    pub fn selectable(&mut self, selection: &Entity<Selection>, item: u64, cx: &mut Context<Self>) {
        if self.selecting.replace((selection.clone(), item)).is_some() {
            return;
        }
        cx.observe(selection, |this, selection, cx| {
            let Some((_, item)) = this.selecting else { return };
            let selected = selection.read(cx).of_item(item);
            if this.selected != selected {
                this.selected = selected;
                cx.notify();
            }
        })
        .detach();
    }

    /// Where it ends.
    pub fn end(&mut self, cx: &mut Context<Self>) -> Spot {
        let whole = self.made(cx);
        let last = whole.lines.len().saturating_sub(1);
        (last, whole.lines.last().map_or(0, Line::length))
    }

    /// Adds what's copied from `from` to `to` in it, or, without one, with what's between it and what's said next.
    pub fn copy(
        &mut self,
        from: Spot,
        to: Option<Spot>,
        into: &mut String,
        cx: &mut Context<Self>,
    ) {
        let whole = self.made(cx);
        for (number, line) in whole.lines.iter().enumerate().skip(from.0) {
            let start = if number == from.0 { from.1 } else { 0 };
            match to {
                Some((last, end)) if number == last => return line.copy(start..end, into),
                Some((last, _)) if number > last => return,
                _ => line.copy(start..line.length(), into),
            }
            into.extend(std::iter::repeat_n('\n', line.after));
        }
    }

    /// `text` is the message's line `number`: what's selected of it, and that it can be.
    pub(super) fn line(
        &self,
        number: usize,
        lines: &[Line],
        text: RichText,
        shows: bool,
        cx: &mut Context<Self>,
    ) -> RichText {
        let (Some((selection, item)), Some(line)) = (&self.selecting, lines.get(number)) else {
            return text;
        };
        let shade = colour(cx.colours().accent_soft);
        let selected = selection.read(cx).of_line(*item, number, line.length());
        let selected = selected.into_iter().flat_map(|(range, goes_on)| {
            let (end, parts) = (range.end, line.shown(range));
            let goes_on = goes_on && line.after > 0;
            parts.into_iter().map(move |range| Selected {
                goes_on: goes_on && range.end == end,
                range,
                colour: shade,
            })
        });
        let selection = selection.clone();
        text.selected(selected).selectable(Some(Selectable {
            selection,
            place: (*item, number),
            shows,
        }))
    }
}
