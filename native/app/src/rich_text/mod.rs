//! Paragraphs with things in the line that aren't text (mentions, custom emoji), backgrounds
//! behind stretches of it, lines broken as Chrome breaks them, Thai too, and right-to-left text in order
//! on each row. GPUI's own text has none of that. The message box and the messages are drawn with it.
//!
//! Everything is worked out in reading order, from the start of the text on. Only a `Row` knows where that is
//! seen (`Run`).
//!
//! A `Paragraph` is made once and kept: what's worked out for it (shapes, rows) stays with it.

mod drawing;
mod rows;
mod shape;

use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, Bounds, Font, FontFeatures, FontStyle, FontWeight, Hsla, Pixels, Point,
    SharedString, Size, Window, font, point, px, size,
};
use unicode_segmentation::UnicodeSegmentation;
use voicaw_client::segment::{Directions, line_breaks};

use crate::assets::{FONT, code_font};
pub use drawing::{Cursor, Over, RichText, Selectable, Selected};
use rows::Layout;
use shape::{ObjectSize, Shape};
pub use voicaw_client::book::Align;

/// How a stretch of text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub size: Pixels,
    pub colour: Hsla,
    pub weight: FontWeight,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    /// Another font than the app's.
    pub family: Option<&'static str>,
    /// How far it's above the line it's on.
    pub raised: Pixels,
    /// It makes its row at least this high. None: only what's most of the text does.
    pub line_height: Option<Pixels>,
    /// Its numbers are all as wide as each other.
    pub tabular: bool,
    /// Emoji that stand as pictures would, of the look's size: how far below the baseline.
    pub picture_below: Option<Pixels>,
}

impl Look {
    pub fn plain(size: Pixels, colour: Hsla) -> Self {
        let weight = FontWeight::NORMAL;
        Self {
            size,
            colour,
            weight,
            italic: false,
            underline: false,
            strike: false,
            code: false,
            family: None,
            raised: px(0.),
            line_height: None,
            tabular: false,
            picture_below: None,
        }
    }

    fn font(&self, cx: &App) -> Font {
        let style = if self.italic { FontStyle::Italic } else { FontStyle::Normal };
        let family = match self.family {
            Some(family) => family.into(),
            None if self.code => code_font(cx),
            None => FONT.into(),
        };
        let mut font = Font { weight: self.weight, style, ..font(family) };
        if self.tabular {
            font.features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
        }
        font
    }
}

/// A background behind a stretch of text, on each of its rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Backdrop {
    pub range: Range<usize>,
    pub colour: Hsla,
    pub radius: Pixels,
    /// Around it: to the sides (the text moves over for it), and above and below.
    pub padding: Size<Pixels>,
}

/// Where a row's text stands: how much of the row is above the baseline, and how much below.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Baseline {
    pub above: Pixels,
    pub below: Pixels,
}

impl Baseline {
    /// In a row of `line_height` whose main text looks like `look`.
    pub fn new(look: &Look, line_height: Pixels, cx: &App) -> Self {
        let letters = Letters::new(look, cx);
        let above = (line_height - letters.ascent - letters.descent) / 2. + letters.ascent;
        Self { above, below: line_height - above }
    }
}

/// How far a font's letters go up and down from the baseline, in whole pixels as in Chrome.
#[derive(Clone, Copy)]
struct Letters {
    ascent: Pixels,
    descent: Pixels,
}

impl Letters {
    fn new(look: &Look, cx: &App) -> Self {
        let (id, size) = (cx.text_system().resolve_font(&look.font(cx)), look.size);
        let descent = cx.text_system().descent(id, size);
        Self { ascent: cx.text_system().ascent(id, size).round(), descent: descent.abs().round() }
    }
}

/// What stands for an `OBJECT` in the text.
pub struct Object {
    pub element: AnyElement,
    /// How far it goes below the baseline.
    pub below: Pixels,
    /// Its middle is this far above the baseline instead.
    pub middle: Option<Pixels>,
}

/// A row as it's drawn.
pub struct RowPlace {
    pub range: Range<usize>,
    pub bounds: Bounds<Pixels>,
    /// Where each character starts and the last one ends, from the row's left; not if any go from right to left.
    pub stops: Option<Vec<Pixels>>,
}

/// Where the cursor is in a paragraph. Between two rows it can be at the end of the first or the
/// start of the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: usize,
    pub at_row_end: bool,
}

#[derive(Default)]
struct Worked {
    shape: Option<(Vec<ObjectSize>, Rc<Shape>)>,
    layout: Option<Rc<Layout>>,
    /// What it was before an edit: most of its shapes are the same.
    before: Option<Rc<Paragraph>>,
    /// Where it was drawn last.
    drawn: Option<Bounds<Pixels>>,
}

pub struct Paragraph {
    text: SharedString,
    /// What most of it looks like, and so how high its rows are.
    main: Look,
    /// Each with where it ends.
    looks: Vec<(usize, Look)>,
    backdrops: Vec<Backdrop>,
    breaks: Vec<usize>,
    /// If any of it goes from right to left.
    directions: Option<Directions>,
    line_height: Pixels,
    /// However wide that is.
    is_one_row: bool,
    align: Align,
    /// Of the first row.
    indent: Pixels,
    worked: RefCell<Worked>,
}

impl Paragraph {
    /// One line of text. `looks`: each with where it ends, all of the text between them.
    pub fn new(
        text: SharedString,
        main: Look,
        looks: Vec<(usize, Look)>,
        backdrops: Vec<Backdrop>,
        line_height: Pixels,
    ) -> Self {
        let breaks = line_breaks(&text);
        let directions = Directions::new(&text);
        let worked = RefCell::default();
        Self {
            text,
            main,
            looks,
            backdrops,
            breaks,
            directions,
            line_height,
            is_one_row: false,
            align: Align::Start,
            indent: px(0.),
            worked,
        }
    }

    /// None of these goes on on another row, if it fits on one.
    pub fn unbroken(mut self, ranges: &[Range<usize>]) -> Self {
        let is_inside = |at: usize| ranges.iter().any(|range| range.start < at && at < range.end);
        self.breaks.retain(|at| !is_inside(*at));
        self
    }

    /// `indent`: how much further in the first row starts, or further out.
    pub fn aligned(self, align: Align, indent: Pixels) -> Self {
        Self { align, indent, ..self }
    }

    pub fn in_one_row(self) -> Self {
        Self { is_one_row: true, ..self }
    }

    /// `before`: the same line before an edit, if there was one. Its shapes are used again.
    pub fn edited_from(self, before: Option<Rc<Self>>) -> Self {
        if let Some(before) = &before {
            // Two edits before it's drawn: the shapes are the first one's.
            let mut worked = before.worked.borrow_mut();
            let older = worked.before.take().filter(|_| worked.shape.is_none());
            drop(worked);
            self.worked.borrow_mut().before = older.or(Some(before.clone()));
        }
        self
    }

    fn look_at(&self, at: usize) -> &Look {
        let found = self.looks.partition_point(|(end, _)| *end <= at);
        self.looks.get(found).map_or(&self.main, |(_, look)| look)
    }

    /// The room that backdrops starting or ending at `at` want beside them there.
    fn padding_at(&self, at: usize, edge: impl Fn(&Range<usize>) -> usize) -> Pixels {
        let there = self.backdrops.iter().filter(|one| edge(&one.range) == at);
        there.fold(px(0.), |sum, one| sum + one.padding.width)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    fn shape_with(
        &self,
        objects: &[(Size<Pixels>, Pixels)],
        window: &Window,
        cx: &App,
    ) -> Rc<Shape> {
        let objects = objects.iter().map(|(size, below)| ObjectSize { size: *size, below: *below });
        self.shape(&objects.collect::<Vec<_>>(), window, cx)
    }

    /// How large it is in `width`, before it's drawn. `objects`: how large each is, and how far below the baseline.
    pub fn size_in(
        &self,
        width: Pixels,
        objects: &[(Size<Pixels>, Pixels)],
        window: &Window,
        cx: &App,
    ) -> Size<Pixels> {
        let shape = self.shape_with(objects, window, cx);
        self.lay_out(&shape, Some(width), window, cx).size
    }

    /// As narrow as its longest word lets it be, and on one row.
    pub fn widths(
        &self,
        objects: &[(Size<Pixels>, Pixels)],
        window: &Window,
        cx: &App,
    ) -> (Pixels, Pixels) {
        let shape = self.shape_with(objects, window, cx);
        let (mut start, mut widest) = (0, 0_f32);
        for end in self.breaks.iter().copied().chain([self.text.len()]) {
            let word = self.text[start..end].trim_end_matches(shape::is_space).len();
            widest = widest.max(shape.x_at(start + word) - shape.x_at(start));
            start = end;
        }
        (px(widest), px(shape.end))
    }

    /// Where it was drawn last.
    pub fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.worked.borrow().drawn
    }

    pub fn rows(&self) -> usize {
        self.worked.borrow().layout.as_ref().map_or(1, |layout| layout.rows.len())
    }

    /// What `of` says about the layout and where it's drawn, if it has been.
    fn drawn<T>(&self, of: impl FnOnce(&Layout, Bounds<Pixels>) -> T) -> Option<T> {
        let worked = self.worked.borrow();
        Some(of(worked.layout.as_ref()?, worked.drawn?))
    }

    pub fn row_of(&self, spot: Spot) -> usize {
        self.drawn(|layout, _| layout.row_of(spot)).unwrap_or(0)
    }

    pub fn row_start(&self, row: usize) -> Spot {
        let start = self.drawn(|layout, _| layout.rows.get(row).map_or(0, |row| row.range.start));
        Spot { at: start.unwrap_or(0), at_row_end: false }
    }

    pub fn row_end(&self, row: usize) -> Spot {
        let end = self.drawn(|layout, _| layout.row_end(row)).flatten();
        end.unwrap_or(Spot { at: self.text.len(), at_row_end: false })
    }

    /// Where the rows are on the window, if it's drawn.
    pub fn row_places(&self) -> Vec<RowPlace> {
        let places = self.drawn(|layout, bounds| {
            let rows = layout.rows.iter().map(|row| {
                let (left, right) = row.ends();
                let in_order = !row.seen.iter().any(|run| run.goes_back);
                RowPlace {
                    range: row.range.clone(),
                    bounds: Bounds::new(point(left, row.top), size(right - left, row.height))
                        + bounds.origin,
                    stops: in_order.then(|| row.stops.iter().map(|(_, x)| *x).collect()),
                }
            });
            rows.collect()
        });
        places.unwrap_or_default()
    }

    /// How far right on the window the place `at` in one of the rows is; not if that goes from right to left.
    pub fn x_in_row(&self, row: &RowPlace, at: usize) -> Option<Pixels> {
        let letters = self.text[row.range.clone()].grapheme_indices(true);
        let index = letters.take_while(|(start, _)| row.range.start + start < at).count();
        let stops = row.stops.as_ref()?;
        Some(row.bounds.left() + *stops.get(index).or(stops.last())?)
    }

    /// The place in `row` nearest to `x` on the window.
    pub fn nearest(&self, row: usize, x: Pixels) -> Spot {
        let nearest = self.drawn(|layout, bounds| {
            let on = layout.rows.get(row)?;
            let (stops, x) = (&on.stops, on.read(x - bounds.left()));
            let next = stops.partition_point(|(_, stop)| *stop <= x);
            let near = match (next.checked_sub(1), stops.get(next)) {
                (Some(before), Some(after)) if x - stops[before].1 <= after.1 - x => before,
                (Some(before), None) => before,
                _ => next,
            };
            let end = layout.row_end(row)?;
            let at = stops.get(near)?.0;
            Some(if at == end.at { end } else { Spot { at, at_row_end: false } })
        });
        nearest.flatten().unwrap_or(Spot { at: 0, at_row_end: false })
    }

    /// The character that `position` on the window is on.
    pub fn character_under(&self, position: Point<Pixels>) -> Option<usize> {
        let under = self.drawn(|layout, bounds| {
            let at = position - bounds.origin;
            let row = layout.rows.iter().find(|row| at.y < row.top + row.height)?;
            let x = row.read(at.x);
            let next = row.stops.partition_point(|(_, stop)| *stop <= x);
            // After the last one is the end of the row.
            if next == row.stops.len() {
                return None;
            }
            Some(row.stops.get(next.checked_sub(1)?)?.0)
        });
        under.flatten()
    }

    /// The place nearest to `position` on the window.
    pub fn spot_at(&self, position: Point<Pixels>) -> Spot {
        let row = self.drawn(|layout, bounds| {
            let y = position.y - bounds.top();
            layout.rows.iter().rposition(|row| row.top <= y).unwrap_or(0)
        });
        self.nearest(row.unwrap_or(0), position.x)
    }

    /// Where the cursor is on the window: as high as the letters.
    pub fn cursor(&self, spot: Spot, cx: &App) -> Option<Bounds<Pixels>> {
        Some(self.cursor_inside(spot, cx)? + self.bounds()?.origin)
    }

    /// The same from the paragraph's own corner, which is known before it's drawn.
    pub fn cursor_inside(&self, spot: Spot, cx: &App) -> Option<Bounds<Pixels>> {
        let letters = Letters::new(&self.main, cx);
        self.worked.borrow().layout.as_ref()?.cursor(spot, letters)
    }
}
