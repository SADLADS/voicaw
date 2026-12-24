//! Paragraphs with things in the line that aren't text (mentions, custom emoji), backgrounds
//! behind stretches of it, and lines broken as Chrome breaks them, Thai too. GPUI's own text has
//! none of that. The message box and the messages are drawn with it.
//!
//! A `Paragraph` is made once and kept: what's worked out for it (shapes, rows) stays with it.

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, Font, FontStyle, FontWeight,
    GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels, Point, ShapedLine, SharedString,
    Size, StrikethroughStyle, Style, TextAlign, TextRun, UnderlineStyle, Window, fill, font, point,
    px, size,
};
use unicode_segmentation::UnicodeSegmentation;
use voicaw_client::{
    editor::OBJECT,
    emoji::emoji_ranges,
    segment::{Place, line_breaks, wrap},
};

use crate::assets::{EMOJI_FONT, FONT, code_font};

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
}

impl Look {
    pub fn plain(size: Pixels, colour: Hsla) -> Self {
        let weight = FontWeight::NORMAL;
        Self { size, colour, weight, italic: false, underline: false, strike: false, code: false }
    }

    fn font(&self, cx: &App) -> Font {
        let style = if self.italic { FontStyle::Italic } else { FontStyle::Normal };
        let family = if self.code { code_font(cx) } else { FONT.into() };
        Font { weight: self.weight, style, ..font(family) }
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
}

#[derive(Clone, Copy, PartialEq)]
struct ObjectSize {
    size: Size<Pixels>,
    below: Pixels,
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
    line_height: Pixels,
    worked: RefCell<Worked>,
}

/// The text on one endless row.
pub struct Shape {
    pieces: Vec<(Range<usize>, Piece)>,
    places: Vec<Place>,
    end: f32,
    objects: Vec<ObjectSize>,
}

enum Piece {
    Text(Box<ShapedLine>),
    Object(usize),
}

/// The rows, for one width.
pub struct Layout {
    width: f32,
    size: Size<Pixels>,
    rows: Vec<Row>,
}

struct Row {
    range: Range<usize>,
    top: Pixels,
    height: Pixels,
    /// How far down the baseline is.
    above: Pixels,
    /// Where each character starts, and the end of the row.
    stops: Vec<(usize, Pixels)>,
    backdrops: Vec<(Bounds<Pixels>, Hsla, Pixels)>,
    texts: Vec<(Point<Pixels>, ShapedLine)>,
    objects: Vec<(usize, Point<Pixels>)>,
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
        let worked = RefCell::default();
        Self { text, main, looks, backdrops, breaks, line_height, worked }
    }

    fn look_at(&self, at: usize) -> &Look {
        let found = self.looks.partition_point(|(end, _)| *end <= at);
        self.looks.get(found).map_or(&self.main, |(_, look)| look)
    }

    /// Where the text is cut into pieces that are shaped apart.
    fn cuts(&self) -> Vec<usize> {
        let mut cuts = vec![0, self.text.len()];
        for (at, object) in self.text.match_indices(OBJECT) {
            cuts.extend([at, at + object.len()]);
        }
        for pair in self.looks.windows(2) {
            if pair[0].1.size != pair[1].1.size {
                cuts.push(pair[0].0);
            }
        }
        for backdrop in self.backdrops.iter().filter(|one| one.padding.width > px(0.)) {
            cuts.extend([backdrop.range.start, backdrop.range.end]);
        }
        cuts.sort_unstable();
        cuts.dedup();
        cuts
    }

    /// The room that backdrops starting or ending at `at` want beside them there.
    fn padding_at(&self, at: usize, edge: impl Fn(&Range<usize>) -> usize) -> Pixels {
        let there = self.backdrops.iter().filter(|one| edge(&one.range) == at);
        there.fold(px(0.), |sum, one| sum + one.padding.width)
    }

    fn shape(&self, objects: &[ObjectSize], window: &Window, cx: &App) -> Rc<Shape> {
        if let Some((sizes, shape)) = &self.worked.borrow().shape
            && sizes == objects
        {
            return shape.clone();
        }
        let mut shape = Shape {
            pieces: Vec::new(),
            places: Vec::with_capacity(self.text.len()),
            end: 0.,
            objects: objects.to_vec(),
        };
        let mut object = 0;
        for cut in self.cuts().windows(2) {
            let range = cut[0]..cut[1];
            let text = &self.text[range.clone()];
            shape.end += f32::from(self.padding_at(range.start, |range| range.start));
            if text.starts_with(OBJECT) {
                shape.places.push(Place { at: range.start, x: shape.end, is_space: false });
                shape.end += objects.get(object).map_or(0., |object| object.size.width.into());
                shape.pieces.push((range.clone(), Piece::Object(object)));
                object += 1;
            } else {
                let line = self.shape_text(range.clone(), window, cx);
                add_places(&mut shape, range.start, text, &line);
                shape.end += f32::from(line.width());
                shape.pieces.push((range.clone(), Piece::Text(line.into())));
            }
            shape.end += f32::from(self.padding_at(range.end, |range| range.end));
        }
        let shape = Rc::new(shape);
        let mut worked = self.worked.borrow_mut();
        worked.shape = Some((objects.to_vec(), shape.clone()));
        worked.layout = None;
        shape
    }

    /// `range`: all of one size, without objects.
    fn shape_text(&self, range: Range<usize>, window: &Window, cx: &App) -> ShapedLine {
        let text = &self.text[range.clone()];
        let mut runs = Vec::new();
        let mut font_size = self.main.size;
        let mut start = range.start;
        let mut emoji =
            emoji_ranges(text).map(|one| range.start + one.start..range.start + one.end).peekable();
        for (end, look) in &self.looks {
            let end = (*end).min(range.end);
            if end <= start {
                continue;
            }
            font_size = look.size;
            let font = look.font(cx);
            while start < end {
                while emoji.next_if(|one| one.end <= start).is_some() {}
                let is_emoji = emoji.peek().is_some_and(|one| one.contains(&start));
                let next =
                    emoji.peek().map_or(end, |one| if is_emoji { one.end } else { one.start });
                let next = next.min(end);
                let line = |wanted: bool| wanted.then_some(px(1.));
                runs.push(TextRun {
                    len: next - start,
                    font: if is_emoji { gpui::font(EMOJI_FONT) } else { font.clone() },
                    color: look.colour,
                    background_color: None,
                    underline: line(look.underline).map(|thickness| UnderlineStyle {
                        thickness,
                        color: Some(look.colour),
                        wavy: false,
                    }),
                    strikethrough: line(look.strike).map(|thickness| StrikethroughStyle {
                        thickness,
                        color: Some(look.colour),
                    }),
                });
                start = next;
            }
        }
        window.text_system().shape_line(SharedString::from(text.to_owned()), font_size, &runs, None)
    }

    fn lay_out(&self, shape: &Shape, width: Option<Pixels>, cx: &App) -> Rc<Layout> {
        // Whatever is wider than the text comes to the same.
        let width = width.map_or(shape.end, |width| f32::from(width).min(shape.end));
        if let Some(layout) = &self.worked.borrow().layout
            && (layout.width - width).abs() < f32::EPSILON
        {
            return layout.clone();
        }
        let mut starts = vec![0];
        starts.extend(wrap(&shape.places, shape.end, &self.breaks, width));
        starts.push(self.text.len());
        let base = Baseline::new(&self.main, self.line_height, cx);
        let mut rows = Vec::with_capacity(starts.len() - 1);
        let mut pieces = shape.pieces.iter().peekable();
        // The rest of a text that goes on over several rows.
        let mut cursor = None;
        let mut top = px(0.);
        for ends in starts.windows(2) {
            let (start, end) = (ends[0], ends[1]);
            let left = shape.x_at(start) - f32::from(self.padding_at(start, |range| range.start));
            let mut baseline = base;
            let mut texts = Vec::new();
            let mut objects = Vec::new();
            while let Some((range, piece)) = pieces.peek() {
                if range.start >= end && !range.is_empty() {
                    break;
                }
                let x = px(shape.x_at(range.start.max(start)) - left);
                match piece {
                    Piece::Object(index) => {
                        if let Some(object) = shape.objects.get(*index) {
                            let above = object.size.height - object.below;
                            baseline.above = baseline.above.max(above);
                            baseline.below = baseline.below.max(object.below);
                            objects.push((*index, point(x, px(0.) - above)));
                        }
                    }
                    Piece::Text(line) => {
                        let cursor = cursor.get_or_insert_with(|| line.cursor());
                        texts.push((
                            point(x, px(0.)),
                            cursor.take_until(range.end.min(end) - range.start),
                        ));
                    }
                }
                if range.end > end {
                    break;
                }
                cursor = None;
                pieces.next();
            }
            let height = baseline.above + baseline.below;
            for (at, line) in &mut texts {
                // `paint` puts each font in the middle of the row; they share a baseline.
                at.y = top + baseline.above - (height + line.ascent - line.descent) / 2.;
            }
            for (_, at) in &mut objects {
                at.y += top + baseline.above;
            }
            let right = shape.x_at(end);
            let row = start..end;
            let backdrops = self.backdrops.iter().filter_map(|one| {
                let bounds = self.backdrop_in(one, &row, shape, cx)?;
                let bounds = Bounds::from_corners(
                    point(px(bounds.0 - left), top + baseline.above - bounds.2),
                    point(px(bounds.1.min(right) - left), top + baseline.above + bounds.3),
                );
                Some((bounds, one.colour, one.radius))
            });
            let backdrops = backdrops.collect();
            let places = shape.places.iter().filter(|place| row.contains(&place.at));
            let stops = places.map(|place| (place.at, px(place.x - left)));
            let stops = stops.chain([(end, px(right - left))]).collect();
            let above = baseline.above;
            rows.push(Row { range: row, top, height, above, stops, backdrops, texts, objects });
            top += height;
        }
        // A pixel more than it may be, so that rounding never makes it wrap.
        let size = size(px(width).ceil(), top);
        let layout = Rc::new(Layout { width, size, rows });
        self.worked.borrow_mut().layout = Some(layout.clone());
        layout
    }

    /// Where it's on this row: left, right (on the endless row), and up and down from the baseline.
    fn backdrop_in(
        &self,
        backdrop: &Backdrop,
        row: &Range<usize>,
        shape: &Shape,
        cx: &App,
    ) -> Option<(f32, f32, Pixels, Pixels)> {
        let start = backdrop.range.start.max(row.start);
        let end = backdrop.range.end.min(row.end);
        if start >= end {
            return None;
        }
        let starts_here = start == backdrop.range.start;
        let padding = if starts_here { backdrop.padding.width } else { px(0.) };
        let letters = Letters::new(self.look_at(start), cx);
        let up = letters.ascent + backdrop.padding.height;
        let down = letters.descent + backdrop.padding.height;
        // Its padding at the end is already in where the next character is.
        Some((shape.x_at(start) - f32::from(padding), shape.x_at(end), up, down))
    }
}

impl Paragraph {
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

    /// The place in `row` nearest to `x` on the window.
    pub fn nearest(&self, row: usize, x: Pixels) -> Spot {
        let nearest = self.drawn(|layout, bounds| {
            let stops = &layout.rows.get(row)?.stops;
            let x = x - bounds.left();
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
            let next = row.stops.partition_point(|(_, stop)| *stop <= at.x);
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

impl Layout {
    fn row_of(&self, spot: Spot) -> usize {
        let row = self.rows.iter().rposition(|row| row.range.start <= spot.at).unwrap_or(0);
        if spot.at_row_end && row > 0 && self.rows[row].range.start == spot.at {
            row - 1
        } else {
            row
        }
    }

    fn row_end(&self, row: usize) -> Option<Spot> {
        let end = self.rows.get(row)?.range.end;
        Some(Spot { at: end, at_row_end: row + 1 < self.rows.len() })
    }

    fn cursor(&self, spot: Spot, letters: Letters) -> Option<Bounds<Pixels>> {
        let row = &self.rows[self.row_of(spot)];
        // Inside the row, however far its spaces stick out.
        let x = row.x_at(spot.at)?.min(px(self.width));
        let top = row.top + row.above - letters.ascent;
        Some(Bounds::new(point(x, top), size(px(1.), letters.ascent + letters.descent)))
    }
}

impl Row {
    fn x_at(&self, at: usize) -> Option<Pixels> {
        let found = self.stops.partition_point(|(stop, _)| *stop < at);
        self.stops.get(found).map(|(_, x)| *x)
    }
}

impl Shape {
    fn x_at(&self, at: usize) -> f32 {
        let found = self.places.partition_point(|place| place.at < at);
        self.places.get(found).map_or(self.end, |place| place.x)
    }
}

/// Where each character of a shaped text is, as people see characters.
fn add_places(shape: &mut Shape, start: usize, text: &str, line: &ShapedLine) {
    let glyphs = || line.runs.iter().flat_map(|run| run.glyphs.iter());
    // Right-to-left text comes the other way round.
    let in_order = glyphs().map(|glyph| glyph.index).is_sorted();
    let mut ahead = glyphs().peekable();
    for (at, letter) in text.grapheme_indices(true) {
        let x = if in_order {
            while ahead.next_if(|glyph| glyph.index < at).is_some() {}
            ahead.peek().map_or(line.width(), |glyph| glyph.position.x)
        } else {
            line.x_for_index(at)
        };
        let is_space = matches!(letter, " " | "\t");
        shape.places.push(Place { at: start + at, x: shape.end + f32::from(x), is_space });
    }
}

pub struct Selected {
    pub range: Range<usize>,
    /// The end of the line is selected too.
    pub goes_on: bool,
    pub colour: Hsla,
}

pub struct Cursor {
    pub spot: Spot,
    /// None while it blinks.
    pub colour: Option<Hsla>,
}

/// Draws a paragraph.
pub struct RichText {
    paragraph: Rc<Paragraph>,
    objects: Vec<Object>,
    selected: Option<Selected>,
    cursor: Option<Cursor>,
}

impl RichText {
    fn paint_selected(&self, row: &Row, origin: Point<Pixels>, window: &mut Window) {
        // How much of the end of a line shows as selected.
        const LINE_END: Pixels = px(4.);
        let Some(selected) = &self.selected else { return };
        let start = selected.range.start.max(row.range.start);
        let end = selected.range.end.min(row.range.end);
        let to_end = selected.goes_on && row.range.end == self.paragraph.text.len();
        if start > end || (start == end && !to_end) {
            return;
        }
        let (Some(left), Some(right)) = (row.x_at(start), row.x_at(end)) else { return };
        let right = if to_end { right + LINE_END } else { right };
        let bounds = Bounds::from_corners(point(left, row.top), point(right, row.top + row.height));
        window.paint_quad(fill(bounds + origin, selected.colour));
    }
}

impl RichText {
    /// `objects`: one for each `OBJECT` in the paragraph.
    pub fn new(paragraph: Rc<Paragraph>, objects: Vec<Object>) -> Self {
        Self { paragraph, objects, selected: None, cursor: None }
    }

    pub fn selected(mut self, selected: Option<Selected>) -> Self {
        self.selected = selected;
        self
    }

    pub fn cursor(mut self, cursor: Option<Cursor>) -> Self {
        self.cursor = cursor;
        self
    }
}

impl Element for RichText {
    type RequestLayoutState = Rc<Shape>;
    type PrepaintState = Rc<Layout>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Rc<Shape>) {
        let natural = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let mut objects = Vec::with_capacity(self.objects.len());
        for object in &mut self.objects {
            let size = object.element.layout_as_root(natural, window, cx);
            objects.push(ObjectSize { size, below: object.below });
        }
        let shape = self.paragraph.shape(&objects, window, cx);
        let (paragraph, shaped) = (self.paragraph.clone(), shape.clone());
        let id =
            window.request_measured_layout(Style::default(), move |known, available, _, cx| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
                });
                paragraph.lay_out(&shaped, width, cx).size
            });
        (id, shape)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        shape: &mut Rc<Shape>,
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<Layout> {
        let layout = self.paragraph.lay_out(shape, Some(bounds.size.width), cx);
        self.paragraph.worked.borrow_mut().drawn = Some(bounds);
        for (index, at) in layout.rows.iter().flat_map(|row| &row.objects) {
            if let Some(object) = self.objects.get_mut(*index) {
                object.element.prepaint_at(bounds.origin + *at, window, cx);
            }
        }
        layout
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Rc<Shape>,
        layout: &mut Rc<Layout>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let seen = window.content_mask().bounds;
        let rows = layout.rows.iter().filter(|row| {
            let top = bounds.top() + row.top;
            top < seen.bottom() && top + row.height > seen.top()
        });
        for row in rows {
            for (at, colour, radius) in &row.backdrops {
                window.paint_quad(fill(*at + bounds.origin, *colour).corner_radii(*radius));
            }
            self.paint_selected(row, bounds.origin, window);
            for (at, line) in &row.texts {
                // It only fails for a glyph that can't be drawn, which then isn't there.
                let _ =
                    line.paint(bounds.origin + *at, row.height, TextAlign::Left, None, window, cx);
            }
            for (index, _) in &row.objects {
                if let Some(object) = self.objects.get_mut(*index) {
                    object.element.paint(window, cx);
                }
            }
        }
        if let Some(Cursor { spot, colour: Some(colour), .. }) = &self.cursor
            && let Some(bounds) = self.paragraph.cursor(*spot, cx)
        {
            window.paint_quad(fill(bounds, *colour));
        }
    }
}
