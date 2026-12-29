//! Draws a paragraph.

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, CursorStyle, Element, ElementId, Entity,
    GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId, PathBuilder,
    Pixels, Point, Style, TextAlign, Window, fill, point, px, size,
};

use crate::selecting::Selection;

use super::{
    Object, Paragraph, Spot,
    rows::{Layout, Row, spans},
    shape::{ObjectSize, Shape},
};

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

/// It can be selected with the mouse.
pub struct Selectable {
    pub selection: Entity<Selection>,
    /// The item it's in, and which of its lines it is.
    pub place: (u64, usize),
    /// Whether the pointer looks like it.
    pub shows: bool,
}

/// What lies over a stretch of text, as large as it is on a row: the first is given 0, those on more rows what comes after.
pub type Over = Box<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// Draws a paragraph.
pub struct RichText {
    paragraph: Rc<Paragraph>,
    objects: Vec<Object>,
    misspelled: (Vec<Range<usize>>, Hsla),
    selected: Vec<Selected>,
    selectable: Option<Selectable>,
    over: Vec<(Range<usize>, Over)>,
    /// Once they're placed.
    lying: Vec<AnyElement>,
    cursor: Option<Cursor>,
}

impl RichText {
    /// `objects`: one for each `OBJECT` in the paragraph.
    pub fn new(paragraph: Rc<Paragraph>, objects: Vec<Object>) -> Self {
        let misspelled = (Vec::new(), Hsla::default());
        Self {
            paragraph,
            objects,
            misspelled,
            selected: Vec::new(),
            selectable: None,
            over: Vec::new(),
            lying: Vec::new(),
            cursor: None,
        }
    }

    /// Where to draw a wavy line, and its colour.
    pub fn misspelled(mut self, misspelled: (Vec<Range<usize>>, Hsla)) -> Self {
        self.misspelled = misspelled;
        self
    }

    pub fn selected(mut self, selected: impl IntoIterator<Item = Selected>) -> Self {
        self.selected = selected.into_iter().collect();
        self
    }

    pub fn selectable(mut self, selectable: Option<Selectable>) -> Self {
        self.selectable = selectable;
        self
    }

    pub fn over(mut self, over: Vec<(Range<usize>, Over)>) -> Self {
        self.over = over;
        self
    }

    pub fn cursor(mut self, cursor: Option<Cursor>) -> Self {
        self.cursor = cursor;
        self
    }
}

impl RichText {
    /// As wavy as Chrome's line.
    fn paint_misspelled(&self, row: &Row, origin: Point<Pixels>, window: &mut Window) {
        const BELOW: Pixels = px(5.);
        const STEP: Pixels = px(3.5);
        const BEND: Pixels = px(4.5);
        let (ranges, colour) = &self.misspelled;
        for range in ranges {
            let (start, end) = (range.start.max(row.range.start), range.end.min(row.range.end));
            if start >= end {
                continue;
            }
            let (Some(from), Some(to)) = (row.x_at(start), row.x_at(end)) else { continue };
            for (left, right) in spans(&row.seen, from, to) {
                let mut at = origin + point(left, row.top + row.above + BELOW);
                let bounds = Bounds::new(at - point(px(0.), BEND), size(right - left, BEND * 2.));
                let mut wave = PathBuilder::stroke(px(1.));
                wave.move_to(at);
                while at.x < bounds.right() {
                    let (middle, next) = (at.x + STEP, at.x + STEP * 2.);
                    let bends = (point(middle, at.y + BEND), point(middle, at.y - BEND));
                    at.x = next;
                    wave.cubic_bezier_to(at, bends.0, bends.1);
                }
                // A line with places is always drawn.
                let Ok(wave) = wave.build() else { continue };
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_path(wave, *colour);
                });
            }
        }
    }

    fn paint_selected(
        &self,
        selected: &Selected,
        row: &Row,
        origin: Point<Pixels>,
        window: &mut Window,
    ) {
        // How much of the end of a line shows as selected.
        const LINE_END: Pixels = px(4.);
        let start = selected.range.start.max(row.range.start);
        let end = selected.range.end.min(row.range.end);
        let to_end = selected.goes_on && row.range.end == self.paragraph.text.len();
        if start > end || (start == end && !to_end) {
            return;
        }
        let (Some(from), Some(to)) = (row.x_at(start), row.x_at(end)) else { return };
        let mut spans = spans(&row.seen, from, to);
        if let Some((_, right)) = row.stops.last().filter(|_| to_end) {
            match spans.last_mut().filter(|last| last.1 >= *right - px(0.01)) {
                Some(last) => last.1 += LINE_END,
                None => spans.push((*right, *right + LINE_END)),
            }
        }
        for (left, right) in spans {
            let corners = (point(left, row.top), point(right, row.top + row.height));
            let bounds = Bounds::from_corners(corners.0, corners.1);
            window.paint_quad(fill(bounds + origin, selected.colour));
        }
    }
}

impl Element for RichText {
    type RequestLayoutState = Rc<Shape>;
    /// With where the pointer's on its text.
    type PrepaintState = (Rc<Layout>, Vec<Hitbox>);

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
            let below = object.middle.map_or(object.below, |middle| size.height / 2. - middle);
            objects.push(ObjectSize { size, below });
        }
        let shape = self.paragraph.shape(&objects, window, cx);
        let (paragraph, shaped) = (self.paragraph.clone(), shape.clone());
        let id = window.request_measured_layout(
            Style::default(),
            move |known, available, window, cx| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
                });
                paragraph.lay_out(&shaped, width, window, cx).size
            },
        );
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
    ) -> (Rc<Layout>, Vec<Hitbox>) {
        let layout = self.paragraph.lay_out(shape, Some(bounds.size.width), window, cx);
        self.paragraph.worked.borrow_mut().drawn = Some(bounds);
        for (index, at) in layout.rows.iter().flat_map(|row| &row.objects) {
            if let Some(object) = self.objects.get_mut(*index) {
                object.element.prepaint_at(bounds.origin + *at, window, cx);
            }
        }
        let mut rows = Vec::new();
        if let Some(Selectable { selection, place, shows }) = &self.selectable {
            let paragraph = self.paragraph.clone();
            selection.update(cx, |this, _| this.is_drawn(*place, paragraph, bounds));
            if *shows {
                let of_row = |row: &Row| {
                    let right = row.stops.last().map_or(px(0.), |(_, right)| *right);
                    let at = Bounds::new(point(px(0.), row.top), size(right, row.height));
                    window.insert_hitbox(at + bounds.origin, HitboxBehavior::Normal)
                };
                rows = layout.rows.iter().map(of_row).collect();
            }
        }
        for (range, over) in &self.over {
            let mut places = Vec::new();
            for row in &layout.rows {
                let (start, end) = (range.start.max(row.range.start), range.end.min(row.range.end));
                let (Some(from), Some(to)) = (row.x_at(start), row.x_at(end)) else { continue };
                if start < end {
                    let on_row = spans(&row.seen, from, to).into_iter();
                    places.extend(on_row.map(|(left, right)| {
                        let at = bounds.origin + point(left, row.top);
                        Bounds::new(at, size(right - left, row.height))
                    }));
                }
            }
            for (index, place) in places.into_iter().enumerate() {
                let mut over = over(index, window, cx);
                over.prepaint_as_root(place.origin, place.size.into(), window, cx);
                self.lying.push(over);
            }
        }
        (layout, rows)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Rc<Shape>,
        (layout, on_text): &mut (Rc<Layout>, Vec<Hitbox>),
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in on_text {
            window.set_cursor_style(CursorStyle::IBeam, row);
        }
        let seen = window.content_mask().bounds;
        let rows = layout.rows.iter().filter(|row| {
            let top = bounds.top() + row.top;
            top < seen.bottom() && top + row.height > seen.top()
        });
        for row in rows {
            for (at, colour, radius) in &row.backdrops {
                window.paint_quad(fill(*at + bounds.origin, *colour).corner_radii(*radius));
            }
            for selected in &self.selected {
                self.paint_selected(selected, row, bounds.origin, window);
            }
            self.paint_misspelled(row, bounds.origin, window);
            for (at, line) in &row.texts {
                // It only fails for a glyph that can't be drawn, which then isn't there.
                let _ =
                    line.paint(bounds.origin + *at, row.height, TextAlign::Left, None, window, cx);
            }
            for (at, width, style) in &row.lines {
                window.paint_underline(bounds.origin + *at, *width, style);
            }
            for (index, _) in &row.objects {
                if let Some(object) = self.objects.get_mut(*index) {
                    object.element.paint(window, cx);
                }
            }
        }
        for over in &mut self.lying {
            over.paint(window, cx);
        }
        if let Some(Cursor { spot, colour: Some(colour), .. }) = &self.cursor
            && let Some(bounds) = self.paragraph.cursor(*spot, cx)
        {
            window.paint_quad(fill(bounds, *colour));
        }
    }
}
