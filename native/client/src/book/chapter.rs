//! A chapter as it's shown: paragraphs, tables and lines between them one under another, each with where it is.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use super::page::{At, Kind, Page};
use super::sheet::{Said, Seen, Sheet, style};
use super::style::{
    Align, BOTTOM, Display, Family, LEFT, Length, Letters, Mark, Property, RIGHT, Sides, Style, TOP,
};

/// Stands for a picture in the text.
pub const OBJECT: char = '\u{fffc}';
/// How wide a page is at most, by its text's size (`.epub-reader-page`): what's a part of that, but goes down.
const WIDTH: f32 = 42.;
/// More pieces, or cells, than this of a chapter aren't shown: there's no such book.
const MOST: usize = 100_000;
/// Longer text than this goes on in a piece of its own.
const LONGEST: usize = 100_000;
/// How deep something can be that has its own place.
const DEEPEST: usize = 200;

/// How far from a side: so many pixels, and this part of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inset {
    pub pixels: f32,
    pub part: f32,
}

impl Inset {
    pub fn of(self, whole: f32) -> f32 {
        self.pixels + self.part * whole
    }

    fn and(self, pixels: f32, part: f32) -> Self {
        Self { pixels: self.pixels + pixels, part: self.part + part }
    }

    fn times(self, times: f32) -> Self {
        Self { pixels: self.pixels * times, part: self.part * times }
    }
}

/// Where a link leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// A chapter, and what in it.
    Place(usize, String),
    /// `http:`, `https:` or `mailto:`, nothing else.
    Web(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A file of the book's.
    File(String),
    /// A drawing (SVG), and the page that it's in.
    Drawing(String, String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub source: Source,
    pub alt: String,
    /// `Auto`: as it is.
    pub width: Length,
    pub height: Length,
    pub most_width: Length,
}

/// How a stretch of text looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub size: f32,
    pub weight: u16,
    pub is_italic: bool,
    pub is_underlined: bool,
    pub is_struck: bool,
    pub families: Arc<[Family]>,
    /// How far it's above the line it's on.
    pub raised: f32,
    pub is_link: bool,
    pub line_height: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    /// With no line breaks in it.
    pub text: String,
    /// Each with where it ends.
    pub looks: Vec<(usize, Look)>,
    pub links: Vec<(Range<usize>, Link)>,
    /// Where each stands.
    pub pictures: Vec<(usize, Picture)>,
    pub align: Align,
    pub indent: Inset,
    /// Of the block it is, whatever's in it. None before it's known.
    pub main: Option<Look>,
    /// 1 to 6.
    pub heading: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Text(Text),
    Table(Table),
    /// Only its frame.
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// Between the one before and it.
    pub above: f32,
    pub left: Inset,
    pub right: Inset,
    /// A list's, left of it.
    pub mark: Option<String>,
    pub what: What,
}

/// Lines round some of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub pieces: Range<usize>,
    pub left: Inset,
    pub right: Inset,
    /// How far it starts above the first of them, and ends below the last.
    pub above: f32,
    pub below: f32,
    pub lines: Sides<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    pub pieces: Vec<Piece>,
    pub frames: Vec<Frame>,
    /// Below the last.
    pub below: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub flow: Flow,
    pub columns: usize,
    pub rows: usize,
    pub padding: Sides<f32>,
    pub lines: Sides<f32>,
    /// What it asks for.
    pub width: Length,
    /// Where what's in it is, if it's higher: 0 at its top, 1 at its bottom.
    pub down: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub rows: Vec<Vec<Cell>>,
    /// As wide as there's room, whatever's in it.
    pub is_wide: bool,
    pub is_centred: bool,
    /// Its cells share the lines between them.
    pub is_joined: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapter {
    pub flow: Flow,
    /// Which piece each place with a name is at.
    pub places: HashMap<String, usize>,
}

/// What isn't shown at all, with all that's in it, as DOMPurify has it.
const LEFT_OUT: [&str; 15] = [
    "script",
    "noscript",
    "template",
    "iframe",
    "audio",
    "video",
    "style",
    "title",
    "head",
    "noembed",
    "noframes",
    "plaintext",
    "xmp",
    "canvas",
    "colgroup",
];

/// Of which only what's in them is shown (`FORBID_TAGS` in `sanitize.js`).
const OPENED: [&str; 16] = [
    "frame", "frameset", "object", "embed", "applet", "portal", "form", "input", "button",
    "select", "option", "optgroup", "textarea", "datalist", "output", "dialog",
];

fn is_left_out(name: &str) -> bool {
    LEFT_OUT.contains(&name)
}

fn plain() -> &'static Sheet {
    static PLAIN: LazyLock<Sheet> = LazyLock::new(|| Sheet::read(include_str!("plain.css")));
    &PLAIN
}

fn readers() -> &'static Sheet {
    static READERS: LazyLock<Sheet> = LazyLock::new(|| Sheet::read(include_str!("reader.css")));
    &READERS
}

pub struct Made<'a> {
    pub page: &'a Page,
    pub sheets: &'a [Arc<Sheet>],
    /// How large its text is.
    pub size: f32,
    /// Where a link of its leads, if anywhere.
    pub link: &'a dyn Fn(&str) -> Option<Link>,
    /// Which file of the book a picture of its is.
    pub file: &'a dyn Fn(&str) -> Option<String>,
    /// The page's own.
    pub path: &'a str,
}

pub fn chapter(of: &Made<'_>) -> Chapter {
    let root = of.page.named("body").next().unwrap_or(0);
    let seen = Seen::new(of.page, root, "epub-body");
    let left = Left::new(MOST);
    let mut makes = Makes {
        of,
        seen: &seen,
        flow: Growing::default(),
        names: Vec::new(),
        numbers: HashMap::new(),
        left: &left,
    };
    let style = makes.style(root, &Style::new(of.size));
    makes.block(root, &style, Around::default());
    let (flow, places) = makes.done();
    // The first of a name counts.
    let mut all = HashMap::new();
    for (name, at) in places {
        all.entry(name).or_insert(at);
    }
    Chapter { flow, places: all }
}

/// What a piece is in.
#[derive(Clone, Copy, Default)]
struct Around {
    left: Inset,
    right: Inset,
    depth: usize,
    heading: Option<u8>,
}

#[derive(Default)]
struct Growing {
    pieces: Vec<Piece>,
    frames: Vec<Frame>,
    /// How far below the last one it is now, and the margins there, which don't add up: the greatest, and the least of
    /// those under nothing.
    down: f32,
    margins: (f32, f32),
    text: Text,
    /// Of the block that the text is in.
    block: Option<(Style, Around)>,
    /// It's the first line of its block.
    is_first: bool,
    mark: Option<String>,
}

impl Growing {
    fn margin(&mut self, by: f32) {
        let (most, least) = self.margins;
        self.margins = (most.max(by), least.min(by));
    }

    /// Something's there: the margins before it don't join those after it.
    fn settle(&mut self) {
        let (most, least) = std::mem::take(&mut self.margins);
        self.down += most + least;
    }

    fn put(&mut self, around: Around, what: What, left: &Left) {
        if left.get() == 0 {
            return;
        }
        left.set(left.get() - 1);
        self.settle();
        let above = std::mem::take(&mut self.down);
        let mark = self.mark.take();
        self.pieces.push(Piece { above, left: around.left, right: around.right, mark, what });
    }
}

/// Whether it's the book's, whether it's in the element itself, and how much it says of it: what's greater counts later.
type Order = (bool, bool, u32);

/// How many pieces there may still be.
type Left = std::cell::Cell<usize>;

struct Makes<'a> {
    of: &'a Made<'a>,
    seen: &'a Seen<'a>,
    flow: Growing,
    /// Each with the piece it's at.
    names: Vec<(String, usize)>,
    /// Of lists' items.
    numbers: HashMap<At, i32>,
    left: &'a Left,
}

impl Makes<'_> {
    fn style(&self, at: At, around: &Style) -> Style {
        let own = self.of.page.attribute(at, "style").map(style).unwrap_or_default();
        let mut all: Vec<(Order, &[Said])> = Vec::new();
        let own_sheets = self.of.sheets.iter().map(Arc::as_ref);
        let sheets = std::iter::once(plain()).chain(own_sheets).chain([readers()]);
        for (from, sheet) in sheets.enumerate() {
            let of = sheet.of(self.seen, at).into_iter();
            all.extend(of.map(|(weight, said)| ((from > 0, false, weight), said)));
        }
        all.push(((true, true, 0), &own));
        all.sort_by_key(|(order, _)| *order);
        let hints = self.hints(at);
        let (browsers, own) = all.split_at(all.partition_point(|((is_books, ..), _)| !is_books));
        let normal = said(browsers, false).chain(&hints).chain(said(own, false));
        around.with(normal.chain(said(own, true)))
    }

    /// What it says in the way that pages did before there were stylesheets.
    fn hints(&self, at: At) -> Vec<Property> {
        let (page, mut said) = (self.of.page, Vec::new());
        let name = page.name(at);
        let align = page.attribute(at, "align").map(str::to_ascii_lowercase);
        if !matches!(name, "img" | "table") {
            said.extend(match align.as_deref() {
                Some("center" | "middle") => Some(Property::Align(Align::Center)),
                Some("right") => Some(Property::Align(Align::Right)),
                Some("left") => Some(Property::Align(Align::Start)),
                Some("justify") => Some(Property::Align(Align::Justify)),
                _ => None,
            });
        }
        if matches!(name, "img" | "svg" | "table" | "td" | "th" | "hr") {
            let length = |name| {
                let value = page.attribute(at, name)?.trim();
                let number = |text: &str| text.parse::<f32>().ok().filter(|it| *it > 0.);
                match value.strip_suffix('%') {
                    Some(part) => number(part).map(|it| Length::Part(it / 100.)),
                    None => number(value.trim_end_matches("px")).map(Length::Pixels),
                }
            };
            said.extend(length("width").map(Property::Width));
            said.extend(length("height").map(Property::Height));
        }
        let border = page.attribute(at, "border").and_then(|it| it.trim().parse::<f32>().ok());
        if let (Some(width), "table" | "img") = (border.filter(|it| *it > 0.), name) {
            for side in 0..4 {
                said.extend([
                    Property::Line4(side, Length::Pixels(width)),
                    Property::IsLined(side, true),
                ]);
            }
        }
        said
    }

    /// Whatever's asked for by this name is at the next piece.
    fn name(&mut self, at: At) {
        let page = self.of.page;
        let is_link = page.name(at) == "a";
        let names = [page.attribute(at, "id"), page.attribute(at, "name").filter(|_| is_link)];
        let names = names.into_iter().flatten().filter(|name| !name.is_empty());
        let next = self.flow.pieces.len();
        self.names.extend(names.map(|name| (name.to_owned(), next)));
    }

    fn children(&mut self, at: At, style: &Style, link: Option<&Link>, around: Around) {
        let page = self.of.page;
        for child in &page.node(at).children {
            match &page.node(*child).kind {
                Kind::Text(text) => self.text(text, style, link),
                Kind::Element { name, .. } => self.element(*child, name, style, link, around),
                Kind::Other => {}
            }
        }
    }

    fn element(
        &mut self,
        at: At,
        name: &str,
        around_style: &Style,
        link: Option<&Link>,
        mut around: Around,
    ) {
        let page = self.of.page;
        around.depth += 1;
        if let Some(level @ 1..=6) = name.strip_prefix('h').and_then(|level| level.parse().ok()) {
            around.heading = Some(level);
        }
        if is_left_out(name) || around.depth > DEEPEST {
            return;
        }
        if OPENED.contains(&name) {
            return self.children(at, around_style, link, around);
        }
        let style = self.style(at, around_style);
        if style.own.display == Display::None {
            return;
        }
        let leads = page.attribute(at, "href").filter(|_| name == "a");
        let own_link = leads.and_then(|href| (self.of.link)(href));
        let link = own_link.as_ref().or(link);
        let is_inline = style.own.display == Display::Inline;
        match name {
            "br" => {
                self.name(at);
                self.end_line(true);
            }
            "img" | "svg" | "image" if !style.is_hidden => {
                let Some(picture) = self.picture(at, name, &style) else {
                    let alt = page.attribute(at, "alt").unwrap_or_default();
                    return self.text(alt, &style, link);
                };
                if is_inline {
                    self.name(at);
                    self.put_picture(picture, &style, link);
                } else {
                    self.framed(at, &style, around, |this, around| {
                        this.flow.block = Some((style.clone(), around));
                        this.put_picture(picture, &style, link);
                        this.end_line(false);
                    });
                }
            }
            "img" | "svg" | "image" => {}
            _ if is_inline => {
                self.name(at);
                self.children(at, &style, link, around);
            }
            _ if style.own.display == Display::Table => self.table(at, &style, around),
            _ => {
                if style.own.display == Display::Item {
                    self.flow.mark = self.mark(at, &style);
                }
                self.block_with(at, &style, link, around);
            }
        }
    }

    fn block(&mut self, at: At, style: &Style, around: Around) {
        self.block_with(at, style, None, around);
    }

    fn block_with(&mut self, at: At, style: &Style, link: Option<&Link>, around: Around) {
        self.framed(at, style, around, |this, around| {
            this.flow.is_first = true;
            this.flow.block = Some((style.clone(), around));
            this.children(at, style, link, around);
            this.end_line(false);
        });
        // A mark of a list's that has nothing to stand beside.
        self.flow.mark = None;
    }

    /// Something with its own place: what's done by `inside`, with its margins, lines and padding round it.
    fn framed(
        &mut self,
        at: At,
        style: &Style,
        around: Around,
        inside: impl FnOnce(&mut Self, Around),
    ) {
        self.end_line(false);
        let before = self.flow.block.take();
        self.name(at);
        let down = |length: Length| length.of(WIDTH * self.of.size);
        let (margin, padding, lines) = (style.own.margin, style.own.padding, style.lines());
        let (above, below) = (down(margin[TOP]), down(margin[BOTTOM]));
        let (over, under) =
            (down(padding[TOP]) + lines[TOP], down(padding[BOTTOM]) + lines[BOTTOM]);
        let (outside, within) = placed(style, around, lines);
        let first = self.flow.pieces.len();
        self.flow.margin(above);
        let is_lined = lines.iter().any(|width| *width > 0.);
        let mut start = 0.;
        if over > 0. || is_lined {
            self.flow.settle();
            start = self.flow.down;
            self.flow.down += over;
        }
        inside(self, within);
        self.end_line(false);
        if under > 0. || is_lined {
            self.flow.settle();
        }
        if is_lined {
            if self.flow.pieces.len() == first && self.left.get() > 0 {
                // Nothing in it.
                let padding = std::mem::replace(&mut self.flow.down, start) - start;
                self.flow.put(outside, What::Nothing, self.left);
                self.flow.down = padding + down(style.own.height);
                start = 0.;
            } else {
                start = self.flow.pieces.get(first).map_or(0., |piece| piece.above) - start;
            }
            self.flow.down += under;
            let pieces = first..self.flow.pieces.len();
            let (left, right) = (outside.left, outside.right);
            let below = self.flow.down;
            self.flow.frames.push(Frame { pieces, left, right, above: start, below, lines });
        } else {
            self.flow.down += under;
        }
        self.flow.margin(below);
        self.flow.block = before;
        self.flow.is_first = false;
    }

    /// What number each of the list's that it's in has.
    fn number(&mut self, at: At) -> Option<i32> {
        let page = self.of.page;
        if !self.numbers.contains_key(&at) {
            let number = |at: At, name| page.attribute(at, name)?.trim().parse::<i32>().ok();
            let list = page.node(at).parent?;
            let mut next = number(list, "start").unwrap_or(1);
            for item in page.elements(list).filter(|item| page.name(*item) == "li") {
                let own = number(item, "value").unwrap_or(next);
                self.numbers.insert(item, own);
                next = own.saturating_add(1);
            }
        }
        self.numbers.get(&at).copied()
    }

    fn mark(&mut self, at: At, style: &Style) -> Option<String> {
        let mut numbered =
            |write: fn(i32) -> String| self.number(at).map(|it| format!("{}.", write(it)));
        match style.mark {
            Mark::None => None,
            Mark::Disc => Some("•".into()),
            Mark::Circle => Some("◦".into()),
            Mark::Square => Some("▪".into()),
            Mark::Number => numbered(|it| it.to_string()),
            Mark::Numbers2 => numbered(|it| format!("{it:02}")),
            Mark::Letter => numbered(letters),
            Mark::LargeLetter => numbered(|it| letters(it).to_uppercase()),
            Mark::Roman => numbered(roman),
            Mark::LargeRoman => numbered(|it| roman(it).to_uppercase()),
        }
    }

    // ------------------------------------------------------------ text

    fn text(&mut self, new: &str, style: &Style, link: Option<&Link>) {
        if style.is_hidden {
            return;
        }
        if style.keeps_space {
            let mut lines = new.split('\n');
            self.write(&lines.next().unwrap_or_default().replace('\t', "    "), style, link);
            for line in lines {
                self.end_line(true);
                self.write(&line.trim_end_matches('\r').replace('\t', "    "), style, link);
            }
            return;
        }
        let mut out = String::with_capacity(new.len());
        let there = &self.flow.text.text;
        let mut is_after_space = there.is_empty() || there.ends_with(' ');
        for c in new.chars() {
            let is_space = matches!(c, ' ' | '\n' | '\r' | '\t' | '\u{c}');
            if !is_space {
                out.push(if c == OBJECT { '\u{fffd}' } else { c });
            } else if !is_after_space {
                out.push(' ');
            }
            is_after_space = is_space;
        }
        self.write(&out, style, link);
    }

    fn write(&mut self, new: &str, style: &Style, link: Option<&Link>) {
        if new.is_empty() {
            return;
        }
        let most = new.floor_char_boundary(LONGEST.saturating_sub(self.flow.text.text.len()));
        if most < new.len() && self.flow.text.text.len() + new.len() > LONGEST + 4 {
            self.write(&new[..most], style, link);
            self.end_line(true);
            return self.write(&new[most..], style, link);
        }
        let text = &mut self.flow.text;
        let start = text.text.len();
        match style.letters {
            Letters::AsWritten => text.text.push_str(new),
            Letters::Large => text.text.push_str(&new.to_uppercase()),
            Letters::Small => text.text.push_str(&new.to_lowercase()),
            Letters::Words => {
                let mut is_inside =
                    text.text.chars().next_back().is_some_and(char::is_alphanumeric);
                for c in new.chars() {
                    if is_inside {
                        text.text.push(c)
                    } else {
                        text.text.extend(c.to_uppercase())
                    }
                    is_inside = c.is_alphanumeric() || is_inside && matches!(c, '\'' | '’');
                }
            }
        }
        let end = text.text.len();
        let look = look(style, link.is_some());
        match text.looks.last_mut().filter(|(_, last)| *last == look) {
            Some(last) => last.0 = end,
            None => text.looks.push((end, look)),
        }
        if let Some(link) = link {
            match text.links.last_mut().filter(|(at, last)| at.end == start && last == link) {
                Some(last) => last.0.end = end,
                None => text.links.push((start..end, link.clone())),
            }
        }
    }

    /// `is_broken`: another one of the same paragraph comes, so this one's there even with nothing in it.
    fn end_line(&mut self, is_broken: bool) {
        let mut text = std::mem::take(&mut self.flow.text);
        let Some((style, around)) = self.flow.block.clone() else { return };
        if !style.keeps_space {
            let end = text.text.trim_end_matches(' ').len();
            text.text.truncate(end);
            text.looks.iter_mut().for_each(|look| look.0 = look.0.min(end));
            text.looks.dedup_by(|later, before| later.0 == before.0);
            text.looks.retain(|look| look.0 > 0);
            text.links.iter_mut().for_each(|link| link.0.end = link.0.end.min(end));
            text.links.retain(|link| !link.0.is_empty());
        }
        if text.text.is_empty() && !is_broken {
            return;
        }
        text.align = style.align;
        text.heading = around.heading;
        text.main = Some(look(&style, false));
        if std::mem::take(&mut self.flow.is_first) {
            text.indent = match style.indent {
                Length::Part(part) => Inset { pixels: 0., part },
                length => Inset { pixels: length.of(0.), part: 0. },
            };
        }
        self.flow.put(around, What::Text(text), self.left);
    }

    fn picture(&self, at: At, name: &str, style: &Style) -> Option<Picture> {
        let page = self.of.page;
        let source = if name == "svg" {
            Source::Drawing(page.drawing(at), self.of.path.to_owned())
        } else {
            Source::File(page.link(at).and_then(|link| (self.of.file)(link))?)
        };
        let alt = page.attribute(at, "alt").unwrap_or_default().trim().to_owned();
        Some(Picture {
            source,
            alt,
            width: style.own.width,
            height: style.own.height,
            most_width: style.own.most_width,
        })
    }

    fn put_picture(&mut self, picture: Picture, style: &Style, link: Option<&Link>) {
        let at = self.flow.text.text.len();
        self.write(&OBJECT.to_string(), style, link);
        self.flow.text.pictures.push((at, picture));
    }

    // ------------------------------------------------------------ tables

    fn table(&mut self, at: At, style: &Style, around: Around) {
        let (mut rows, mut captions) = (Vec::new(), Vec::new());
        self.rows(at, style, 0, &mut rows, &mut captions);
        for (caption, style) in captions {
            self.block(caption, &style, around);
        }
        self.framed(at, style, around, |this, around| {
            let next = this.flow.pieces.len();
            let margin = style.own.margin;
            let mut table = Table {
                rows: Vec::new(),
                is_wide: style.own.width != Length::Auto,
                is_centred: margin[LEFT] == Length::Auto && margin[RIGHT] == Length::Auto,
                is_joined: style.is_joined,
            };
            for (row, style) in rows {
                let mut cells = Vec::new();
                for (cell, style) in this.cells(row, &style) {
                    if this.left.get() == 0 {
                        break;
                    }
                    this.left.set(this.left.get() - 1);
                    cells.push(this.cell(cell, &style, around.depth, next));
                }
                table.rows.push(cells);
            }
            if table.rows.iter().any(|row| !row.is_empty()) {
                this.flow.put(around, What::Table(table), this.left);
            }
        });
    }

    fn rows(
        &mut self,
        at: At,
        style: &Style,
        depth: usize,
        rows: &mut Vec<(At, Style)>,
        captions: &mut Vec<(At, Style)>,
    ) {
        let page = self.of.page;
        for child in page.elements(at) {
            let style = self.style(child, style);
            match style.own.display {
                Display::Row => rows.push((child, style)),
                Display::Caption => captions.push((child, style)),
                Display::Rows if depth == 0 => self.rows(child, &style, 1, rows, captions),
                _ => {}
            }
        }
    }

    fn cells(&self, row: At, style: &Style) -> Vec<(At, Style)> {
        let all = self.of.page.elements(row).map(|at| (at, self.style(at, style)));
        all.filter(|(at, style)| {
            style.own.display != Display::None && !is_left_out(self.of.page.name(*at))
        })
        .collect()
    }

    /// `next`: the piece that its table is.
    fn cell(&mut self, at: At, style: &Style, depth: usize, next: usize) -> Cell {
        let page = self.of.page;
        let mut inside = Makes {
            of: self.of,
            seen: self.seen,
            flow: Growing::default(),
            names: Vec::new(),
            numbers: HashMap::new(),
            left: self.left,
        };
        // The cell itself has its padding and lines.
        let mut plain = style.clone();
        plain.own = style.inside().own;
        inside.block(at, &plain, Around { depth: depth + 1, ..Around::default() });
        let (flow, names) = inside.done();
        self.names.extend(names.into_iter().map(|(name, _)| (name, next)));
        let over = |name| {
            let count = page.attribute(at, name).and_then(|it| it.trim().parse().ok());
            count.unwrap_or(1_usize).clamp(1, 100)
        };
        let padding = style.own.padding.map(|length| length.of(0.));
        Cell {
            flow,
            columns: over("colspan"),
            rows: over("rowspan"),
            padding,
            lines: style.lines(),
            width: style.own.width,
            down: style.own.down.unwrap_or(0.5),
        }
    }

    fn done(mut self) -> (Flow, Vec<(String, usize)>) {
        self.end_line(false);
        self.flow.settle();
        let last = self.flow.pieces.len().saturating_sub(1);
        self.names.iter_mut().for_each(|(_, at)| *at = (*at).min(last));
        let Growing { pieces, frames, down, .. } = self.flow;
        (Flow { pieces, frames, below: down }, self.names)
    }
}

/// Those of them that are `!important`, or that aren't.
fn said<'a>(
    all: &[(Order, &'a [Said])],
    wanted: bool,
) -> impl Iterator<Item = &'a Property> + Clone {
    let all = all.iter().flat_map(|(_, said)| said.iter());
    all.filter(move |(_, is_important)| *is_important == wanted).map(|(it, _)| it)
}

fn look(style: &Style, is_link: bool) -> Look {
    Look {
        size: style.size,
        weight: style.weight,
        is_italic: style.is_italic,
        is_underlined: style.is_underlined,
        is_struck: style.is_struck,
        families: style.families.clone(),
        raised: style.raised,
        is_link,
        line_height: style.line_height(),
    }
}

/// Where something is, and what's in it.
fn placed(style: &Style, around: Around, lines: Sides<f32>) -> (Around, Around) {
    // How wide what it's in is.
    let whole = Inset {
        pixels: -around.left.pixels - around.right.pixels,
        part: 1. - around.left.part - around.right.part,
    };
    let known = |length: Length| match length {
        Length::Part(part) => whole.times(part),
        length => Inset { pixels: length.of(0.), part: 0. },
    };
    let add = |to: Inset, by: Inset| to.and(by.pixels, by.part);
    let (margin, padding) = (style.own.margin, style.own.padding);
    let (mut left, mut right) = (known(margin[LEFT]), known(margin[RIGHT]));
    let beside = [LEFT, RIGHT].map(|side| known(padding[side]).and(lines[side], 0.));
    let is_table = style.own.display == Display::Table;
    if style.own.width != Length::Auto {
        let mut width = known(style.own.width);
        if !is_table {
            width = add(add(width, beside[0]), beside[1]);
        }
        let rest = add(add(add(whole, width.times(-1.)), left.times(-1.)), right.times(-1.));
        match (margin[LEFT], margin[RIGHT]) {
            (Length::Auto, Length::Auto) => (left, right) = (rest.times(0.5), rest.times(0.5)),
            (Length::Auto, _) => left = add(left, rest),
            _ => right = add(right, rest),
        }
    }
    let (left, right) = (add(around.left, left), add(around.right, right));
    let outside = Around { left, right, ..around };
    (outside, Around { left: add(left, beside[0]), right: add(right, beside[1]), ..around })
}

/// a, b... z, aa, ab...
fn letters(number: i32) -> String {
    let Ok(mut left @ 1..) = u32::try_from(number) else { return number.to_string() };
    let mut out = Vec::new();
    while left > 0 {
        left -= 1;
        out.push(char::from(b'a' + (left % 26) as u8));
        left /= 26;
    }
    out.iter().rev().collect()
}

fn roman(number: i32) -> String {
    const ALL: [(i32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if !(1..4000).contains(&number) {
        return number.to_string();
    }
    let (mut left, mut out) = (number, String::new());
    for (value, letters) in ALL {
        while left >= value {
            out.push_str(letters);
            left -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(body: &str, css: &str) -> Chapter {
        let page = Page::read(&format!("<html><body>{body}</body></html>"));
        let link = |href: &str| href.strip_prefix('#').map(|to| Link::Place(0, to.to_owned()));
        let file = |src: &str| Some(src.to_owned());
        let sheets = [Arc::new(Sheet::read(css))];
        chapter(&Made {
            page: &page,
            sheets: &sheets,
            size: 10.,
            link: &link,
            file: &file,
            path: "a",
        })
    }

    fn text(piece: &Piece) -> &Text {
        let What::Text(text) = &piece.what else { panic!("{piece:?} is no text") };
        text
    }

    fn texts(flow: &Flow) -> Vec<&str> {
        flow.pieces.iter().map(|piece| text(piece).text.as_str()).collect()
    }

    fn aboves(flow: &Flow) -> Vec<f32> {
        flow.pieces.iter().map(|piece| piece.above.round()).collect()
    }

    #[test]
    fn spaces_are_as_in_a_browser() {
        let made = made(
            "\n <p> One\n  <b> two </b> three </p> \n <p> </p>x<pre> a\n\n  b\n</pre>y <br/>z<br/><br/>",
            "",
        );
        assert_eq!(texts(&made.flow), ["One two three", "x", " a", "", "  b", "y", "z", ""]);
        let looks = text(&made.flow.pieces[0]).looks.iter().map(|it| (it.0, it.1.weight));
        assert_eq!(looks.collect::<Vec<_>>(), [(4, 400), (8, 700), (13, 400)]);
    }

    #[test]
    fn margins_join_unless_something_is_between_them() {
        let two = "<p>a</p><p class='b'>b</p>";
        assert_eq!(aboves(&made(two, ".b { margin: 3em 0 }").flow), [10., 30.]);
        assert_eq!(aboves(&made(two, ".b { margin: -4px 0 }").flow), [10., 6.]);
        assert_eq!(aboves(&made(two, "p { margin: 0 }").flow), [0., 0.]);
        let inside = |css: &str| {
            let made = made("<div class='d'><div class='d'><p>a</p></div></div><p>b</p>", css);
            (aboves(&made.flow), made.flow.below)
        };
        assert_eq!(inside(""), (vec![10., 10.], 10.));
        assert_eq!(inside(".d { margin: 2em }"), (vec![20., 20.], 10.));
        assert_eq!(inside(".d { padding: 1px }"), (vec![12., 22.], 10.));
        // A tenth of the page's 420.
        assert_eq!(aboves(&made("<p style='margin-top: 10%'>a</p>", "").flow), [42.]);
    }

    #[test]
    fn everything_is_where_it_says() {
        let made = made(
            "<blockquote><p>a</p></blockquote><div style='width: 50%; margin: 0 auto'>b</div>
            <div style='margin-left: 10%'><p style='margin-left: 10%; text-indent: 2em'>c<br/>d</p></div>",
            "",
        );
        let at = |n: usize| {
            let piece = &made.flow.pieces[n];
            let indent = text(piece).indent.of(100.);
            (piece.left.of(100.).round(), piece.right.of(100.).round(), indent)
        };
        let expected = [(40., 40., 0.), (25., 25., 0.), (19., 0., 20.), (19., 0., 0.)];
        assert_eq!([at(0), at(1), at(2), at(3)], expected);
    }

    #[test]
    fn lines_go_round_what_they_are_said_of() {
        let css = ".d { border: 2px solid; padding: 3px; margin: 5px }";
        let flow = made("a<div class='d'><p>b</p><p>c</p></div>d<div class='d'></div>", css).flow;
        assert_eq!(aboves(&flow), [0., 20., 10., 20., 5.]);
        let [round, empty] = &flow.frames[..] else { panic!("two") };
        assert_eq!((round.pieces.clone(), round.lines), (1..3, [2.; 4]));
        assert_eq!((round.above, round.below), (15., 15.));
        assert_eq!((round.left.pixels, flow.pieces[1].left.pixels), (5., 10.));
        assert_eq!((empty.pieces.clone(), empty.above, empty.below), (4..5, 0., 10.));
        let line = made("a<hr/>b", "").flow;
        assert_eq!((aboves(&line), line.frames[0].below), (vec![0., 5., 7.], 2.));
    }

    #[test]
    fn lists_have_their_marks() {
        let list = "<ol start='3'><li>a<ul><li>b</li></ul></li><li value='9'><p>c</p><p>d</p></li><li>e</li></ol>";
        let marks = |css: &str| {
            let marks =
                made(list, css).flow.pieces.into_iter().map(|it| it.mark.unwrap_or_default());
            marks.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(marks(""), "3. ◦ 9.  10.");
        assert_eq!(
            marks("ol { list-style: upper-roman } ul { list-style: none }"),
            "III.  IX.  X."
        );
        assert_eq!([letters(1), letters(26), letters(27), letters(0)], ["a", "z", "aa", "0"]);
        assert_eq!([roman(1994), roman(4000)], ["mcmxciv", "4000"]);
    }

    #[test]
    fn what_counts_most_wins() {
        let weight = |css: &str, own: &str| {
            let made = made(&format!("<p class='a' id='b' style='{own}'>x</p>"), css);
            text(&made.flow.pieces[0]).looks[0].1.weight
        };
        let three = "#b { font-weight: 1 } .a { font-weight: 2 } p { font-weight: 3 }";
        assert_eq!(weight(three, ""), 1);
        assert_eq!(weight("p { font-weight: 1 } p { font-weight: 2 }", ""), 2);
        assert_eq!(weight("#b { font-weight: 1 }", "font-weight: 5"), 5);
        let important = ".a { font-weight: 1 !important } #b { font-weight: 2 }";
        assert_eq!(weight(important, "font-weight: 5"), 1);
        let align = |css: &str| text(&made("<h2 align='center'>x</h2>", css).flow.pieces[0]).align;
        assert_eq!((align(""), align("* { text-align: right }")), (Align::Center, Align::Right));
    }

    #[test]
    fn links_pictures_and_places() {
        let page = made(
            "<h1 id='top'>A</h1><p>x <a href='#top' id='l'>to <i>it</i></a><a href='javascript:x'> no</a>
            <a name='n'/>é<img src='p.png' alt=' P ' width='50%'/></p><p id='end'></p>",
            "",
        );
        let places = [("top", 0), ("l", 1), ("n", 1), ("end", 1)];
        assert_eq!(page.places, places.map(|(name, at)| (name.to_owned(), at)).into());
        let one = text(&page.flow.pieces[1]);
        assert_eq!(one.text, "x to it no é\u{fffc}");
        assert_eq!(one.links, [(2..7, Link::Place(0, "top".into()))]);
        assert_eq!(text(&page.flow.pieces[0]).heading, Some(1));
        let (at, picture) = &one.pictures[0];
        assert_eq!((&one.text[*at..], picture.alt.as_str()), ("\u{fffc}", "P"));
        assert_eq!(picture.width, Length::Part(0.5));
        assert_eq!(picture.source, Source::File("p.png".into()));
        let drawn = made("<svg width='30'><title>t</title><image href='x'/></svg>", "");
        let (_, picture) = &text(&drawn.flow.pieces[0]).pictures[0];
        assert_eq!(picture.width, Length::Pixels(30.));
        let Source::Drawing(svg, from) = &picture.source else { panic!("a drawing") };
        assert!(svg.contains("<image href=\"x\"") && from == "a");
    }

    #[test]
    fn tables_have_rows_of_cells() {
        let made = made(
            "<table border='1'><caption>C</caption><thead><tr><th>a</th><th colspan='2'>b</th></tr></thead>
            <tr><td rowspan='0' id='x'><p>c</p></td><td/></tr></table>after",
            "td { padding: 4px }",
        );
        assert_eq!(text(&made.flow.pieces[0]).text, "C");
        let What::Table(table) = &made.flow.pieces[1].what else { panic!("a table") };
        let cell = |it: &Cell| (it.columns, it.flow.pieces.len(), it.padding[0]);
        let rows: Vec<Vec<_>> =
            table.rows.iter().map(|row| row.iter().map(cell).collect()).collect();
        assert_eq!(rows, [vec![(1, 1, 1.), (2, 1, 1.)], vec![(1, 1, 4.), (1, 0, 4.)]]);
        assert_eq!((made.places["x"], made.flow.frames.len()), (1, 1));
        assert_eq!(text(&made.flow.pieces[2]).text, "after");
    }

    #[test]
    fn nothing_runs_or_is_shown_that_should_not_be() {
        let flow = made(
            "<script>a</script><style>b</style><iframe>c</iframe><form>d <input value='e'/><button>f</button></form>
            <p hidden=''>g</p><p style='display: none'>h</p><p style='visibility: hidden'>i</p>
            <p style='position: fixed; background: url(https://x/)'>j</p>\u{fffc}",
            "",
        )
        .flow;
        assert_eq!(texts(&flow), ["d f", "j", "\u{fffd}"]);
        assert!(made(&"<div>".repeat(5000), "").flow.pieces.is_empty());
        assert_eq!(made(&"<hr/>".repeat(MOST + 10), "").flow.pieces.len(), MOST);
        let long = made(&"é".repeat(LONGEST), "").flow;
        let whole: usize = texts(&long).iter().map(|text| text.chars().count()).sum();
        assert_eq!((long.pieces.len(), whole), (2, LONGEST));
    }
}
