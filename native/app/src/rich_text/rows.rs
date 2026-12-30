//! A paragraph's rows for one width, and where what's in reading order is seen on them.

use std::{ops::Range, rc::Rc};

use gpui::{
    App, Bounds, Hsla, Pixels, Point, ShapedLine, Size, StrikethroughStyle, UnderlineStyle, Window,
    point, px, size,
};

use voicaw_client::segment::{Place, wrap};

use super::{
    Align, Backdrop, Baseline, Letters, Paragraph, Spot,
    shape::{Piece, Shape, Stretch, is_space},
};

/// How far the emoji font's pictures go below its baseline, of their size.
const EMOJI_DESCENT: f32 = 91. / 512.;

/// The rows, for one width.
pub struct Layout {
    width: f32,
    pub size: Size<Pixels>,
    pub rows: Vec<Row>,
}

pub struct Row {
    pub range: Range<usize>,
    pub top: Pixels,
    pub height: Pixels,
    /// How far down the baseline is.
    pub above: Pixels,
    /// Where each character starts, and the end of the row, in reading order.
    pub stops: Vec<(usize, Pixels)>,
    /// Where that's seen: its parts, in reading order.
    pub seen: Vec<Run>,
    pub backdrops: Vec<(Bounds<Pixels>, Hsla, Pixels)>,
    pub texts: Vec<(Point<Pixels>, ShapedLine)>,
    /// Lines under and through text that goes back, which GPUI would draw beside it.
    pub lines: Vec<(Point<Pixels>, Pixels, UnderlineStyle)>,
    pub objects: Vec<(usize, Point<Pixels>)>,
}

/// A part of a row that's seen in one piece.
#[derive(Default)]
pub struct Run {
    /// In reading order, from the row's start.
    from: Pixels,
    to: Pixels,
    /// Where its left side is seen.
    left: Pixels,
    /// More than it needs, after it: the row goes from side to side.
    room: Pixels,
    pub goes_back: bool,
}

impl Run {
    /// Where `x`, which is in it, is seen; or the other way.
    fn turn(&self, x: Pixels, from: Pixels, to: Pixels) -> Pixels {
        if self.goes_back { to + self.to - self.from - (x - from) } else { to + x - from }
    }

    fn seen(&self, x: Pixels) -> Pixels {
        self.turn(x, self.from, self.left)
    }

    pub fn read(&self, x: Pixels) -> Pixels {
        self.turn(x, self.left, self.from).min(self.to)
    }

    fn right(&self) -> Pixels {
        self.left + self.to - self.from + self.room
    }
}

impl Paragraph {
    /// Where the parts of `row` are seen. `left`: where it starts on the endless row.
    fn seen(&self, row: &Range<usize>, left: f32, right: f32, shape: &Shape) -> Vec<Run> {
        let whole = Run { to: px(right - left), ..Run::default() };
        let Some(directions) = &self.directions else { return vec![whole] };
        let words = row.start + self.text[row.clone()].trim_end_matches(is_space).len();
        let pieces = shape.pieces.iter().map(|(range, _)| range);
        let pieces = pieces.filter(|range| range.start < row.end && range.end > row.start);
        let starts: Vec<usize> = pieces.map(|range| range.start.max(row.start)).collect();
        let x_at = |at: usize| {
            px(shape.x_at(at) - f32::from(self.padding_at(at, |range| range.start)) - left)
        };
        let mut runs: Vec<Run> = (0..starts.len())
            .map(|i| Run {
                from: x_at(starts[i]),
                to: starts.get(i + 1).map_or(whole.to, |next| x_at(*next)),
                left: px(0.),
                room: px(0.),
                goes_back: starts[i] < words && directions.goes_back(starts[i]),
            })
            .collect();
        let levels: Vec<_> = starts.iter().map(|at| (*at < words).then_some(*at)).collect();
        let mut left = px(0.);
        for i in directions.seen(&levels) {
            runs[i].left = left;
            left += runs[i].to - runs[i].from;
        }
        runs
    }

    /// Puts what's seen of `row` where it belongs in `width`.
    fn align(
        &self,
        seen: Vec<Run>,
        row: &Range<usize>,
        left: f32,
        width: f32,
        shape: &Shape,
    ) -> Vec<Run> {
        let words = row.start + self.text[row.clone()].trim_end_matches(is_space).len();
        // Spaces at the end stick out.
        let free = (width - (shape.x_at(words) - left)).max(0.);
        let by = match self.align {
            Align::Start => return seen,
            Align::Right => free,
            Align::Center => free / 2.,
            Align::Justify => {
                let spaces: Vec<_> =
                    self.text[row.start..words].match_indices(' ').map(|(at, _)| at).collect();
                let is_last = row.end == self.text.len();
                if is_last || spaces.is_empty() || self.directions.is_some() {
                    return seen;
                }
                let room = free / spaces.len() as f32;
                let starts: Vec<_> = spaces.iter().map(|at| row.start + at + 1).collect();
                let ends = starts.iter().copied().chain([row.end]);
                let first = [row.start].into_iter().chain(starts.iter().copied());
                let x = |at: usize| if at == 0 { px(0.) } else { px(shape.x_at(at) - left) };
                let run = |(n, (from, to)): (usize, (usize, usize))| Run {
                    from: x(from),
                    to: x(to),
                    left: x(from) + px(room * n as f32),
                    room: if n < spaces.len() { px(room) } else { px(0.) },
                    goes_back: false,
                };
                return first.zip(ends).enumerate().map(run).collect();
            }
        };
        seen.into_iter().map(|run| Run { left: run.left + px(by), ..run }).collect()
    }

    pub fn lay_out(
        &self,
        shape: &Shape,
        width: Option<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Rc<Layout> {
        // Whatever is wider than the text comes to the same.
        let width = width.filter(|_| !self.is_one_row);
        let width = width.map_or(shape.end, |width| match self.align {
            Align::Start => f32::from(width).min(shape.end),
            _ => width.into(),
        });
        if let Some(layout) = &self.worked.borrow().layout
            && (layout.width - width).abs() < f32::EPSILON
        {
            return layout.clone();
        }
        let mut starts = vec![0];
        if self.indent == px(0.) {
            starts.extend(wrap(&shape.places, shape.end, &self.breaks, width));
        } else {
            // The first row starts before its text does.
            let start = Place { at: 0, x: 0., is_space: false };
            let places: Vec<_> = [start].into_iter().chain(shape.places.iter().copied()).collect();
            starts.extend(wrap(&places, shape.end, &self.breaks, width));
        }
        starts.push(self.text.len());
        let base = Baseline::new(&self.main, self.line_height, cx);
        let mut rows = Vec::with_capacity(starts.len() - 1);
        let mut pieces = shape.pieces.iter().peekable();
        // The rest of a text that goes on over several rows.
        let mut cursor = None;
        let mut top = px(0.);
        for ends in starts.windows(2) {
            let (start, end) = (ends[0], ends[1]);
            let left = match start {
                0 => 0.,
                _ => shape.x_at(start) - f32::from(self.padding_at(start, |range| range.start)),
            };
            let right = shape.x_at(end);
            let seen = self.seen(&(start..end), left, right, shape);
            let seen = self.align(seen, &(start..end), left, width, shape);
            let mut baseline = base;
            let mut texts = Vec::new();
            // Which of them go back, and what they were shaped from.
            let mut backwards = Vec::new();
            let mut objects = Vec::new();
            // What's more than a word needs has its line under it too.
            let mut rooms = Vec::new();
            while let Some((range, piece)) = pieces.peek() {
                if range.start >= end && !range.is_empty() {
                    break;
                }
                let on_row = range.start.max(start)..range.end.min(end);
                let look = self.look_at(on_row.start);
                // The emoji font has its own colours: what isn't to be seen isn't drawn.
                let is_seen = look.colour.a > 0.;
                let x = px(shape.x_at(on_row.start) - left);
                if let (Some(line_height), Piece::Text(_)) = (look.line_height, piece) {
                    let own = Baseline::new(look, line_height, cx);
                    baseline.above = baseline.above.max(own.above + look.raised);
                    baseline.below = baseline.below.max(own.below - look.raised);
                }
                match piece {
                    Piece::Object(index) => {
                        if let Some(object) = shape.objects.get(*index) {
                            let above = object.size.height - object.below;
                            baseline.above = baseline.above.max(above);
                            baseline.below = baseline.below.max(object.below);
                            let x = left_of(&seen, x, object.size.width);
                            objects.push((*index, point(x, px(0.) - above)));
                        }
                    }
                    Piece::Text(stretch) if stretch.goes_back => {
                        let whole = on_row == *range;
                        // Or it's a word that's wider than a row.
                        let part = (!whole).then(|| {
                            let (size, runs) = self.runs(on_row.clone(), cx);
                            Rc::new(Stretch::new(&self.text[on_row], true, size, runs, window))
                        });
                        let part = part.as_ref().unwrap_or(stretch);
                        let x = left_of(&seen, x, part.line.width());
                        backwards.push((texts.len(), part.clone()));
                        texts.push((point(x, px(0.)), part.line.clone()));
                    }
                    Piece::Text(stretch) => {
                        let cursor = cursor.get_or_insert_with(|| stretch.line.cursor());
                        let mut lower = px(0.) - look.raised;
                        if let Some(below) = look.picture_below {
                            lower = below - look.size * EMOJI_DESCENT;
                            baseline.above = baseline.above.max((look.size - below).round());
                            baseline.below = baseline.below.max(below);
                        }
                        if seen.iter().all(|run| run.room == px(0.)) {
                            let line = cursor.take_until(on_row.end - range.start);
                            if is_seen {
                                texts.push((point(left_of(&seen, x, line.width()), lower), line));
                            }
                        } else {
                            // Each word by itself: there's more between them.
                            let mut from = on_row.start;
                            while from < on_row.end {
                                let rest = &self.text[from..on_row.end];
                                let to = rest.find(' ').map_or(on_row.end, |at| from + at + 1);
                                let line = cursor.take_until(to - range.start);
                                let x = px(shape.x_at(from) - left);
                                if look.underline && rest[..to - from].ends_with(' ') {
                                    rooms.push((texts.len(), look.colour));
                                }
                                texts.push((point(left_of(&seen, x, line.width()), lower), line));
                                from = to;
                            }
                        }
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
                at.y += top + baseline.above - (height + line.ascent - line.descent) / 2.;
            }
            let lines = backwards.iter().flat_map(|(index, stretch)| {
                let (at, line) = &texts[*index];
                lines_of(stretch, height)
                    .map(|(down, style)| (point(at.x, at.y + down), line.width(), style))
            });
            let mut lines: Vec<_> = lines.collect();
            lines.extend(rooms.iter().filter_map(|(index, shade)| {
                let (at, line) = &texts[*index];
                let right = at.x + line.width();
                let next = seen.iter().map(|run| run.left).find(|next| *next > right - px(0.01))?;
                let down = gpui::underline_y_offset(height, line.ascent, line.descent);
                let color = Some(*shade);
                let style = UnderlineStyle { thickness: px(1.), color, wavy: false };
                Some((point(right, at.y + down), next - right, style))
            }));
            for (_, at) in &mut objects {
                at.y += top + baseline.above;
            }
            let row = start..end;
            let backdrops = self.backdrops.iter().flat_map(|one| {
                let there = self.backdrop_in(one, &row, shape, cx);
                let there = there.into_iter().flat_map(|(from, to, up, down)| {
                    let (from, to) = (px(from - left), px(to.min(right) - left));
                    let (up, down) = (top + baseline.above - up, top + baseline.above + down);
                    spans(&seen, from, to).into_iter().map(move |(left, right)| {
                        Bounds::from_corners(point(left, up), point(right, down))
                    })
                });
                there.map(|bounds| (bounds, one.colour, one.radius))
            });
            let backdrops = backdrops.collect();
            let places = shape.places.iter().filter(|place| row.contains(&place.at));
            let stops = places.map(|place| (place.at, px(place.x - left)));
            let stops = stops.chain([(end, px(right - left))]).collect();
            let above = baseline.above;
            rows.push(Row {
                range: row,
                top,
                height,
                above,
                stops,
                seen,
                backdrops,
                texts,
                lines,
                objects,
            });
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

impl Layout {
    pub fn row_of(&self, spot: Spot) -> usize {
        let row = self.rows.iter().rposition(|row| row.range.start <= spot.at).unwrap_or(0);
        if spot.at_row_end && row > 0 && self.rows[row].range.start == spot.at {
            row - 1
        } else {
            row
        }
    }

    pub fn row_end(&self, row: usize) -> Option<Spot> {
        let end = self.rows.get(row)?.range.end;
        Some(Spot { at: end, at_row_end: row + 1 < self.rows.len() })
    }

    pub(super) fn cursor(&self, spot: Spot, letters: Letters) -> Option<Bounds<Pixels>> {
        let row = &self.rows[self.row_of(spot)];
        // Inside the row, however far its spaces stick out.
        let x = row.seen(row.x_at(spot.at)?).min(px(self.width));
        let top = row.top + row.above - letters.ascent;
        Some(Bounds::new(point(x, top), size(px(1.), letters.ascent + letters.descent)))
    }
}

impl Row {
    /// Where a place that's `x` along the row in reading order is seen.
    fn seen(&self, x: Pixels) -> Pixels {
        let run = self.seen.iter().find(|run| x < run.to).or(self.seen.last());
        run.map_or(x, |run| run.seen(x))
    }

    /// How far along the row in reading order what's seen at `x` is.
    pub fn read(&self, x: Pixels) -> Pixels {
        let on = self.seen.iter().find(|run| run.left <= x && x < run.right());
        match on {
            Some(run) => run.read(x),
            None if x < self.ends().0 => px(0.),
            // Past everything is the row's end.
            None => self.stops.last().map_or(x, |(_, end)| x.max(*end)),
        }
    }

    /// Where its left and right sides are.
    pub fn ends(&self) -> (Pixels, Pixels) {
        let left = self.seen.iter().map(|run| run.left).reduce(Pixels::min).unwrap_or_default();
        let right = self.seen.iter().map(Run::right).reduce(Pixels::max).unwrap_or_default();
        (left, right)
    }

    /// In reading order.
    pub fn x_at(&self, at: usize) -> Option<Pixels> {
        let found = self.stops.partition_point(|(stop, _)| *stop < at);
        self.stops.get(found).map(|(_, x)| *x)
    }
}

/// The lines under and through a stretch, and how far down each is in a row of `height`: where GPUI has them.
fn lines_of(
    stretch: &Stretch,
    height: Pixels,
) -> impl Iterator<Item = (Pixels, UnderlineStyle)> + use<> {
    let (ascent, descent) = (stretch.line.ascent, stretch.line.descent);
    let baseline = (height - ascent - descent) / 2. + ascent;
    // It's all of one look.
    let run = stretch.runs.first();
    let under = run.and_then(|run| run.underline);
    let through = run.and_then(|run| run.strikethrough);
    let under = under.map(|style| (gpui::underline_y_offset(height, ascent, descent), style));
    let through = through.map(|StrikethroughStyle { thickness, color }| {
        ((ascent * 0.5 + baseline) * 0.5, UnderlineStyle { thickness, color, wavy: false })
    });
    under.into_iter().chain(through)
}

/// The left side of something `width` wide that starts at `x` in reading order.
fn left_of(seen: &[Run], x: Pixels, width: Pixels) -> Pixels {
    // Rounding may put it a little before its run.
    const SLACK: Pixels = px(0.01);
    let run = seen.iter().find(|run| x + SLACK < run.to).or(seen.last());
    // A part of a word can be wider than its share of the whole: then it goes on to the right.
    run.map_or(
        x,
        |run| {
            if run.goes_back { (run.seen(x) - width).max(run.left) } else { run.seen(x) }
        },
    )
}

/// Where what's between two places in reading order is seen: from left to right, as few as it can be.
pub fn spans(seen: &[Run], from: Pixels, to: Pixels) -> Vec<(Pixels, Pixels)> {
    const SLACK: Pixels = px(0.01);
    let parts = seen.iter().filter(|run| from.max(run.from) < to.min(run.to));
    let ends = parts.map(|run| {
        let room = if to >= run.to { run.room } else { px(0.) };
        (run.seen(from.max(run.from)), run.seen(to.min(run.to)) + room)
    });
    let mut spans: Vec<_> = ends.map(|(a, b)| (a.min(b), a.max(b))).collect();
    spans.sort_by(|a, b| f32::from(a.0).total_cmp(&b.0.into()));
    spans.dedup_by(|next, last| {
        let touch = next.0 <= last.1 + SLACK;
        if touch {
            last.1 = last.1.max(next.1);
        }
        touch
    });
    spans
}
