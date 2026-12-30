//! A chapter as it's scrolled: only what's nearly seen is drawn, and how large the rest is, is worked out little by
//! little. Until then it's guessed, and whatever's being read stays where it is.

use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, Hsla, KeyDownEvent, MouseButton,
    ObjectFit, Pixels, Role, SharedString, Size, Window, div, img, point, prelude::*, px, size,
};
use voicaw_client::book::{Chapter, Picture, Sides};

use super::laying::{Area, Body, Count, Laid, Lays, Line, collect, count, framed, guess, plain};
use super::pictures::{Natural, Pictures, Shared};
use super::reader::BookReader;
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::rich_text::{Object, Over, RichText, Selectable, Selected};
use crate::scroll::{Place, Reach};
use crate::selecting::{self, Said, Selection};
use crate::ui::{TEXT, colour, text};

/// Round the page (`.epub-reader-scroll`), and how wide it is at most, by its text's size.
const ABOVE: f32 = 24.;
const BESIDE: f32 = 20.;
const WIDEST: f32 = 42.;
/// Above what's under it.
const PAGER: f32 = 32.;
/// How long working out what isn't seen may take of a frame, and of the first one.
const PATIENCE: Duration = Duration::from_millis(4);
const FIRST: Duration = Duration::from_millis(40);
/// What of the window a picture in the page doesn't fill: `100vh - 160px`, with the reader's bar.
const ROUND_PICTURE: f32 = 160.;

/// Where to go once it's known where that is.
#[derive(Clone, Debug)]
pub enum Goal {
    /// How far down, of all there is to scroll.
    Down(f64),
    /// What's called this. Its start if there's no such thing.
    Name(String),
    /// A piece, and how much of that is above.
    Piece(usize, f32),
}

struct Words(Vec<(String, &'static str)>);

impl Said for Words {
    fn copied(&self, range: Range<selecting::Place>, _: &mut App) -> String {
        let (start, end) = (range.start, range.end);
        let mut out = String::new();
        for (number, (text, before)) in
            self.0.iter().enumerate().take(end.line + 1).skip(start.line)
        {
            let from = if number == start.line { start.at } else { 0 };
            let to = if number == end.line { end.at } else { text.len() };
            if number > start.line {
                out.push_str(before);
            }
            out.push_str(&plain(text.get(from..to.min(text.len())).unwrap_or_default()));
        }
        out
    }

    fn all(&self, _: &mut App) -> Option<Range<selecting::Place>> {
        let (last, _) = self.0.last()?;
        let end = selecting::Place { item: 0, line: self.0.len() - 1, at: last.len() };
        Some(selecting::Place::default()..end)
    }
}

/// What its layout is made for.
#[derive(Clone, Copy, Default, PartialEq)]
struct Room {
    width: f32,
    /// Of a picture, at most.
    high: f32,
    shades: (Hsla, Hsla),
}

pub struct Page {
    /// Which chapter it is.
    pub number: usize,
    chapter: Chapter,
    pub pictures: Pictures,
    /// How large its text is.
    size: f32,
    pub selection: Entity<Selection>,
    /// How many lines and pictures are before each piece.
    before: Vec<Count>,
    laid: Vec<Option<Laid>>,
    /// Before this one all of them are.
    laid_to: usize,
    tops: Vec<f32>,
    height: f32,
    room: Room,
    goal: Option<Goal>,
    /// What's at the top of what's seen, and how much of that is above it.
    held: (usize, f32),
    /// Where that was put.
    put: Pixels,
}

/// What's drawn, and where.
pub type Drawn = Vec<(Bounds<Pixels>, AnyElement)>;

impl Page {
    pub fn new(
        number: usize,
        chapter: Chapter,
        natural: Vec<Natural>,
        book: Shared,
        size: f32,
        goal: Goal,
        cx: &mut App,
    ) -> Self {
        let (mut lines, mut pictures): (_, Vec<&Picture>) = (Vec::new(), Vec::new());
        collect(&chapter.flow, "", &mut lines, &mut pictures);
        let pictures = pictures.into_iter().cloned().zip(natural).collect();
        let mut sum = (0, 0);
        let before = chapter.flow.pieces.iter().map(|piece| {
            let (own, more) = (sum, count(piece));
            sum = (sum.0 + more.0, sum.1 + more.1);
            own
        });
        Self {
            number,
            before: before.collect(),
            pictures: Pictures::new(book, pictures),
            size,
            selection: Selection::new(Rc::new(Words(lines)), cx),
            laid: chapter.flow.pieces.iter().map(|_| None).collect(),
            laid_to: 0,
            tops: Vec::new(),
            height: 0.,
            room: Room::default(),
            goal: Some(goal),
            held: (0, 0.),
            put: px(0.),
            chapter,
        }
    }

    /// What's being read, to be gone to in the same chapter made otherwise.
    pub fn now(&self) -> Goal {
        self.goal.clone().unwrap_or(Goal::Piece(self.held.0, self.held.1))
    }

    /// How far down it is, of all there is to scroll.
    pub fn down(&self, place: &Place) -> f64 {
        let Reach { at, furthest, .. } = place.get();
        match self.goal {
            Some(Goal::Down(down)) => down,
            _ if furthest > px(0.) => f64::from(at / furthest),
            _ => 0.,
        }
    }

    pub fn go_to(&mut self, goal: Goal) {
        self.goal = Some(goal);
    }

    /// Where everything is, by what's known.
    fn add_up(&mut self) {
        let mut down = 0.;
        self.tops.clear();
        for (piece, laid) in self.chapter.flow.pieces.iter().zip(&self.laid) {
            down += piece.above;
            self.tops.push(down);
            down += laid.as_ref().map_or_else(|| guess(piece, self.room.width), |it| it.height);
        }
        self.height = (down + self.chapter.flow.below).max(0.);
    }

    /// Where a piece starts, and where the next one does.
    fn span(&self, at: usize) -> (f32, f32) {
        let top = self.tops.get(at).copied().unwrap_or(0.);
        (top, self.tops.get(at + 1).copied().unwrap_or(self.height).max(top + 1.))
    }

    /// The piece that `down` is in, or right under.
    fn piece_at(&self, down: f32) -> usize {
        self.tops.partition_point(|top| *top <= down).saturating_sub(1)
    }

    fn hold(&mut self, at: Pixels) {
        let down = f32::from(at) - ABOVE;
        let piece = self.piece_at(down);
        let (top, next) = self.span(piece);
        // Above the first there's only what's round the page.
        self.held = if down < top {
            (0, (down - top) / self.size)
        } else {
            (piece, (down - top) / (next - top))
        };
    }

    /// Puts what's read where it's read. `under`: how high what's under it is.
    fn put(&mut self, place: &Place, seen: f32, under: f32) {
        let furthest = (ABOVE + self.height + under - seen).max(0.);
        let of_piece = |(piece, part): (usize, f32)| {
            let (top, next) = self.span(piece);
            let by = if part < 0. { part * self.size } else { part * (next - top) };
            ABOVE + top + by
        };
        let at = match &self.goal {
            Some(Goal::Down(down)) => (f64::from(furthest) * down) as f32,
            Some(Goal::Piece(piece, part)) => of_piece((*piece, *part)),
            Some(Goal::Name(name)) => match self.chapter.places.get(name) {
                Some(piece) if !name.is_empty() => of_piece((*piece, 0.)),
                _ => 0.,
            },
            None => of_piece(self.held),
        };
        place.set(Reach { at: px(at), furthest: px(furthest), seen: px(seen) });
        self.put = place.get().at;
    }

    fn lays<'a>(&'a self, window: &'a Window, cx: &'a App) -> Lays<'a> {
        let Room { high, shades, .. } = self.room;
        Lays { high, shades, pictures: &self.pictures, window, cx }
    }

    /// Says whether it wasn't yet.
    fn lay(&mut self, at: usize, window: &Window, cx: &App) -> bool {
        if self.laid[at].is_some() {
            return false;
        }
        let mut before = self.before[at];
        let piece = &self.chapter.flow.pieces[at];
        let laid = self.lays(window, cx).piece(piece, self.room.width, &mut before);
        self.laid[at] = Some(laid);
        true
    }

    /// What's between two heights.
    fn between(&self, from: f32, to: f32) -> Range<usize> {
        let first = self.piece_at(from);
        first..self.tops.partition_point(|top| *top < to).max(first)
    }

    /// All that's seen of it in `bounds`. `under`: how high what's under it is. With where that starts.
    pub fn draw(
        &mut self,
        bounds: Bounds<Pixels>,
        under: f32,
        place: &Place,
        window: &mut Window,
        cx: &mut Context<BookReader>,
    ) -> (Drawn, Pixels) {
        let (wide, seen) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let width = (wide - 2. * BESIDE).clamp(16., WIDEST * self.size);
        let colours = cx.colours();
        let shades = (colour(colours.fg), colour(colours.link));
        let bar = voicaw_client::theme::HEADER_HEIGHT;
        let room = Room { width, high: (seen + bar - ROUND_PICTURE).max(50.), shades };
        let is_first = self.room.width == 0.;
        let at = place.get().at;
        if !is_first && at != self.put {
            // They've scrolled.
            self.goal = None;
            self.hold(at);
        }
        if room != self.room {
            self.room = room;
            self.laid.iter_mut().for_each(|laid| *laid = None);
            self.laid_to = 0;
        }
        let under = PAGER + under + ABOVE;

        let until = Instant::now() + if is_first { FIRST } else { PATIENCE };
        loop {
            self.add_up();
            self.put(place, seen, under);
            let down = f32::from(self.put) - ABOVE;
            // One that's there has moved what's seen: then there may be others.
            let is_new =
                self.between(down, down + seen).fold(false, |is, at| self.lay(at, window, cx) | is);
            if !is_new {
                break;
            }
        }
        while self.laid_to < self.laid.len() && Instant::now() < until {
            self.lay(self.laid_to, window, cx);
            self.laid_to += 1;
        }
        self.add_up();
        self.put(place, seen, under);
        if self.laid_to < self.laid.len() {
            window.request_animation_frame();
        } else if self.goal.take().is_some() {
            self.hold(self.put);
        }

        let down = f32::from(self.put) - ABOVE;
        self.want(down - seen..down + 2. * seen, window.scale_factor(), cx);
        let left = ((wide - width) / 2.).max(BESIDE);
        let corner = (f32::from(bounds.left()) + left, f32::from(bounds.top()) - down);
        let mut drawn = Drawn::new();
        let ends = |at: usize| {
            let top = *self.tops.get(at)?;
            Some((top, top + self.laid[at].as_ref().map_or(0., |laid| laid.height)))
        };
        for frame in &self.chapter.flow.frames {
            let there = framed(frame, width, ends);
            if let Some((area, lines)) =
                there.filter(|((_, top, _, height), _)| *top < down + seen && top + height > down)
            {
                drawn.push(lined(corner, area, lines, shades.0));
            }
        }
        for at in self.between(down, down + seen) {
            if let Some(laid) = &self.laid[at] {
                let corner = (corner.0, corner.1 + self.tops[at]);
                self.draw_piece(laid, corner, &mut drawn, window, cx);
            }
        }
        (drawn, px(corner.1 + self.height + PAGER))
    }

    /// The pictures between two heights are nearly seen, and no others.
    fn want(&mut self, near: Range<f32>, density: f32, cx: &mut Context<BookReader>) {
        let pieces = self.between(near.start, near.end);
        let mut wanted = Vec::new();
        for laid in self.laid[pieces.clone()].iter().flatten() {
            pictures_in(laid, &mut wanted);
        }
        let first = self.before.get(pieces.start).map_or(0, |before| before.1);
        let end = self.before.get(pieces.end).map_or(usize::MAX, |before| before.1);
        self.pictures.keep_only(first..end, cx);
        for (at, (width, height)) in wanted {
            let pixels = |length: f32| (length * density).ceil() as u32;
            self.pictures.want(at, (pixels(width), pixels(height)), cx);
        }
    }

    fn draw_piece(
        &self,
        laid: &Laid,
        corner: (f32, f32),
        drawn: &mut Drawn,
        window: &mut Window,
        cx: &mut Context<BookReader>,
    ) {
        let corner = (corner.0 + laid.left, corner.1);
        match &laid.body {
            Body::Nothing => {}
            Body::Line(line) => {
                if let Some(mark) = &laid.mark {
                    drawn.push(marked(mark, line, corner));
                }
                let area = (0., 0., laid.width, laid.height);
                drawn.push((placed(corner, area), self.draw_line(line, window, cx)));
            }
            Body::Table(table) => {
                let corner = (corner.0 + table.left, corner.1);
                for cell in &table.cells {
                    if cell.lines.iter().any(|line| *line > 0.) {
                        drawn.push(lined(corner, cell.area, cell.lines, self.room.shades.0));
                    }
                    let inside = (corner.0 + cell.inside.0, corner.1 + cell.inside.1);
                    for (area, lines) in &cell.whole.frames {
                        drawn.push(lined(inside, *area, *lines, self.room.shades.0));
                    }
                    for (top, piece) in &cell.whole.pieces {
                        self.draw_piece(piece, (inside.0, inside.1 + top), drawn, window, cx);
                    }
                }
            }
        }
    }

    fn draw_line(
        &self,
        line: &Line,
        window: &mut Window,
        cx: &mut Context<BookReader>,
    ) -> AnyElement {
        let number = line.number;
        let objects = line.pictures.iter().map(|(at, size)| self.object(*at, *size));
        let words = line.paragraph.text();
        let selected = self.selection.read(cx).of_line(0, number, words.len());
        let shade = colour(cx.colours().accent_soft);
        let selected = selected.map(|(range, goes_on)| Selected { range, goes_on, colour: shade });
        let selection =
            Some(Selectable { selection: self.selection.clone(), place: (0, number), shows: true });
        let row = RichText::new(line.paragraph.clone(), objects.collect())
            .selected(selected)
            .selectable(selection)
            .over(self.stops(line, cx));
        let spoken = window.is_a11y_active().then(|| SharedString::from(plain(words)));
        let told = div().id(("line", number)).w_full().when_some(spoken, |it, spoken| {
            let role = line.heading.map_or(Role::Paragraph, |_| Role::Heading);
            let it = it.role(role).aria_label(spoken);
            it.when_some(line.heading, |it, level| it.aria_level(level.into()))
        });
        if line.links.is_empty() {
            return told.child(row).into_any_element();
        }
        let (paragraph, links) = (line.paragraph.clone(), line.links.clone());
        told.on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            // Something was selected, not pressed.
            let is_dragged = this.page().is_some_and(|page| page.selection.read(cx).was_dragged());
            let at = paragraph.character_under(event.position()).filter(|_| !is_dragged);
            let link = at.and_then(|at| links.iter().find(|(range, _)| range.contains(&at)));
            if let Some((_, link)) = link {
                this.follow(link, cx);
            }
        }))
        .child(row)
        .into_any_element()
    }

    /// Its links, for the keyboard, and for those who hear what's there.
    fn stops(&self, line: &Line, cx: &mut Context<BookReader>) -> Vec<(Range<usize>, Over)> {
        let stops = line.links.iter().enumerate().map(|(index, (range, link))| {
            let id = SharedString::from(format!("link-{}-{index}", line.number));
            let label = plain(&line.paragraph.text()[range.clone()]);
            let (this, link, selection) = (cx.weak_entity(), link.clone(), self.selection.clone());
            let over: Over = Box::new(move |piece, window, cx| {
                let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
                let around = ring(&focus, 0., 0., window, cx);
                if piece > 0 {
                    return div()
                        .relative()
                        .size_full()
                        .cursor_pointer()
                        .children(around)
                        .into_any_element();
                }
                let (this, link, selection) = (this.clone(), link.clone(), selection.clone());
                div()
                    .id(id.clone())
                    .named_as(|| format!("link {label}"))
                    .role(Role::Link)
                    .aria_label(label.clone())
                    .track_focus(&focus)
                    .relative()
                    .size_full()
                    .cursor_pointer()
                    // Before it takes the keyboard for itself: selecting can start on it.
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        Selection::pressed(&selection, event, window, cx);
                    })
                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "enter" {
                            cx.stop_propagation();
                            // It's there as long as it's drawn.
                            let _ = this.update(cx, |this, cx| this.follow(&link, cx));
                        }
                    })
                    .children(around)
                    .into_any_element()
            });
            (range.clone(), over)
        });
        stops.collect()
    }

    fn object(&self, at: usize, size: Option<(f32, f32)>) -> Object {
        let alt = self.pictures.of(at).map(|it| it.alt.clone()).unwrap_or_default();
        let element = match (size, self.pictures.image(at)) {
            (None, _) => div().into_any_element(),
            (Some((width, height)), image) => div()
                .id(("picture", at))
                .named_as(|| format!("picture {alt}"))
                .role(Role::Image)
                .aria_label(alt)
                .w(px(width))
                .h(px(height))
                .children(
                    image.map(|it| img(it.clone()).size_full().object_fit(ObjectFit::Contain)),
                )
                .into_any_element(),
        };
        Object { element, below: px(0.), middle: None }
    }
}

fn pictures_in(laid: &Laid, all: &mut Vec<(usize, (f32, f32))>) {
    match &laid.body {
        Body::Line(line) => {
            all.extend(line.pictures.iter().filter_map(|(at, size)| Some((*at, (*size)?))));
        }
        Body::Table(table) => {
            let pieces = table.cells.iter().flat_map(|cell| &cell.whole.pieces);
            pieces.for_each(|(_, piece)| pictures_in(piece, all));
        }
        Body::Nothing => {}
    }
}

fn placed(corner: (f32, f32), (left, top, width, height): Area) -> Bounds<Pixels> {
    Bounds::new(point(px(corner.0 + left), px(corner.1 + top)), size(px(width), px(height)))
}

/// Lines round something.
fn lined(
    corner: (f32, f32),
    area: Area,
    lines: Sides<f32>,
    shade: Hsla,
) -> (Bounds<Pixels>, AnyElement) {
    let [top, right, bottom, left] = lines.map(px);
    let lines = div().size_full().border_color(shade);
    let lines = lines.border_t(top).border_r(right).border_b(bottom).border_l(left);
    (placed(corner, area), lines.into_any_element())
}

/// What's before one of a list's: on the left of it.
fn marked(mark: &str, line: &Line, corner: (f32, f32)) -> (Bounds<Pixels>, AnyElement) {
    let (size_, height) = (f32::from(line.look.size), line.line_height);
    let shade = line.look.colour;
    let bullet = |bullet: gpui::Div| {
        let side = size_ * 0.32;
        let area = (-size_ * 1.1, (height - side) / 2. + size_ / 16., side, side);
        (placed(corner, area), bullet.size_full().into_any_element())
    };
    match mark {
        "•" => bullet(div().rounded_full().bg(shade)),
        "◦" => bullet(div().rounded_full().border_1().border_color(shade)),
        "▪" => bullet(div().bg(shade)),
        _ => {
            const ROOM: f32 = 200.;
            let words = div()
                .size_full()
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .text_size(line.look.size)
                .line_height(px(height))
                .font_weight(line.look.weight)
                .text_color(shade)
                .child(text(format!("{mark} ")));
            (placed(corner, (-ROOM, 0., ROOM, height)), words.into_any_element())
        }
    }
}

/// How wide what's under the page is.
pub fn pager_width(bounds: Bounds<Pixels>) -> Size<Pixels> {
    let width = (f32::from(bounds.size.width) - 2. * BESIDE).clamp(16., WIDEST * TEXT);
    size(px(width), px(0.))
}
