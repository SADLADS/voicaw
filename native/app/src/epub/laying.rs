//! How large each piece of a chapter is, and what's drawn of it.

use std::ops::Range;
use std::rc::Rc;

use gpui::{App, FontWeight, Hsla, Window, px, size};
use voicaw_client::book::{Flow, Frame, Link, Look, OBJECT, Piece, Sides, Text, What};

use super::pictures::Pictures;
use super::table;
use crate::assets::font_of;
use crate::rich_text::{self, Paragraph};

/// How many lines and how many pictures of the chapter come before something.
pub type Count = (usize, usize);

/// Left, top, width and height.
pub type Area = (f32, f32, f32, f32);

pub struct Laid {
    /// In what it's in.
    pub left: f32,
    pub width: f32,
    pub height: f32,
    pub mark: Option<String>,
    pub body: Body,
}

pub enum Body {
    Line(Line),
    Table(table::Laid),
    Nothing,
}

pub struct Line {
    /// Which of the chapter's it is.
    pub number: usize,
    pub paragraph: Rc<Paragraph>,
    pub look: rich_text::Look,
    pub line_height: f32,
    /// Each with how large it is. None: what it's said to be is there instead.
    pub pictures: Vec<(usize, Option<(f32, f32)>)>,
    pub links: Vec<(Range<usize>, Link)>,
    pub heading: Option<u8>,
}

/// All of a flow.
pub struct Whole {
    /// Each with how far down it is.
    pub pieces: Vec<(f32, Laid)>,
    pub frames: Vec<(Area, Sides<f32>)>,
    pub height: f32,
}

pub struct Lays<'a> {
    /// How high a picture may be.
    pub high: f32,
    /// Of text, and of links.
    pub shades: (Hsla, Hsla),
    pub pictures: &'a Pictures,
    pub window: &'a Window,
    pub cx: &'a App,
}

impl Lays<'_> {
    fn look(&self, of: &Look) -> rich_text::Look {
        let shade = if of.is_link { self.shades.1 } else { self.shades.0 };
        rich_text::Look {
            weight: FontWeight(of.weight.into()),
            italic: of.is_italic,
            underline: of.is_underlined,
            strike: of.is_struck,
            family: font_of(&of.families, self.cx),
            raised: px(of.raised),
            line_height: Some(px(of.line_height)),
            ..rich_text::Look::plain(px(of.size), shade)
        }
    }

    /// `width`: what there is for it.
    pub fn line(&self, text: &Text, width: f32, count: &mut Count) -> Option<Line> {
        let main = text.main.as_ref()?;
        let (number, first) = *count;
        *count = (number + 1, first + text.pictures.len());
        let pictures = (0..text.pictures.len())
            .map(|at| (first + at, self.pictures.size(first + at, width, self.high)));
        let looks = text.looks.iter().map(|(end, look)| (*end, self.look(look)));
        let look = self.look(main);
        let paragraph = Paragraph::new(
            text.text.clone().into(),
            look,
            looks.collect(),
            Vec::new(),
            px(main.line_height),
        );
        Some(Line {
            number,
            paragraph: Rc::new(paragraph.aligned(text.align, px(text.indent.of(width)))),
            look,
            line_height: main.line_height,
            pictures: pictures.collect(),
            links: text.links.clone(),
            heading: text.heading,
        })
    }

    /// As they are in the line: how large, and how far below its baseline.
    pub fn objects(&self, line: &Line) -> Vec<(gpui::Size<gpui::Pixels>, gpui::Pixels)> {
        let known = |(width, height)| (size(px(width), px(height)), px(0.));
        line.pictures.iter().map(|(_, size)| known(size.unwrap_or_default())).collect()
    }

    /// `whole`: how wide what it's in is.
    pub fn piece(&self, piece: &Piece, whole: f32, count: &mut Count) -> Laid {
        let left = piece.left.of(whole);
        // However far in it is, a letter fits.
        let width = (whole - left - piece.right.of(whole)).max(16.);
        let (width, height, body) = match &piece.what {
            What::Text(text) => match self.line(text, width, count) {
                Some(line) => {
                    let objects = self.objects(&line);
                    let size = line.paragraph.size_in(px(width), &objects, self.window, self.cx);
                    (width, size.height.into(), Body::Line(line))
                }
                None => (width, 0., Body::Nothing),
            },
            What::Table(of) => {
                let laid = self.table(of, width, count);
                (width, laid.height, Body::Table(laid))
            }
            What::Nothing => (width, 0., Body::Nothing),
        };
        Laid { left, width, height, mark: piece.mark.clone(), body }
    }

    pub fn whole(&self, flow: &Flow, width: f32, count: &mut Count) -> Whole {
        let (mut pieces, mut down) = (Vec::with_capacity(flow.pieces.len()), 0.);
        for piece in &flow.pieces {
            let laid = self.piece(piece, width, count);
            down += piece.above;
            let height = laid.height;
            pieces.push((down, laid));
            down += height;
        }
        let ends = |at: usize| pieces.get(at).map(|(top, laid)| (*top, top + laid.height));
        let frames = flow.frames.iter().filter_map(|frame| framed(frame, width, ends)).collect();
        Whole { pieces, frames, height: (down + flow.below).max(0.) }
    }
}

/// Where a frame is. `ends`: the top and the bottom of a piece.
pub fn framed(
    frame: &Frame,
    whole: f32,
    ends: impl Fn(usize) -> Option<(f32, f32)>,
) -> Option<(Area, Sides<f32>)> {
    let top = ends(frame.pieces.start)?.0 - frame.above;
    let bottom = ends(frame.pieces.end.checked_sub(1)?)?.1 + frame.below;
    let left = frame.left.of(whole);
    let width = whole - left - frame.right.of(whole);
    Some(((left, top, width.max(0.), (bottom - top).max(0.)), frame.lines))
}

/// Of a line without knowing its letters: near enough until it's nearly seen.
pub fn guess(piece: &Piece, whole: f32) -> f32 {
    let width = (whole - piece.left.of(whole) - piece.right.of(whole)).max(16.);
    match &piece.what {
        What::Text(text) => {
            let (size, line) =
                text.main.as_ref().map_or((16., 26.), |it| (it.size, it.line_height));
            (text.text.len() as f32 * size * 0.45 / width).ceil().max(1.) * line
        }
        What::Table(table) => table.rows.len() as f32 * 28.,
        What::Nothing => 0.,
    }
}

/// How many lines and pictures are in it.
pub fn count(piece: &Piece) -> Count {
    match &piece.what {
        What::Text(text) => (1, text.pictures.len()),
        What::Table(table) => {
            let pieces = table.rows.iter().flatten().flat_map(|cell| &cell.flow.pieces);
            pieces.map(count).fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
        }
        What::Nothing => (0, 0),
    }
}

/// Every line's text with what's between the one before and it once they're copied, and the pictures.
pub fn collect<'a>(
    flow: &'a Flow,
    first: &'static str,
    lines: &mut Vec<(String, &'static str)>,
    pictures: &mut Vec<&'a voicaw_client::book::Picture>,
) {
    for (at, piece) in flow.pieces.iter().enumerate() {
        let before = match at {
            0 => first,
            _ if piece.above > 0. => "\n\n",
            _ => "\n",
        };
        match &piece.what {
            What::Text(text) => {
                lines.push((text.text.clone(), before));
                pictures.extend(text.pictures.iter().map(|(_, picture)| picture));
            }
            What::Table(table) => {
                for row in &table.rows {
                    for (at, cell) in row.iter().enumerate() {
                        let before = if at == 0 { "\n" } else { "\t" };
                        collect(&cell.flow, before, lines, pictures);
                    }
                }
            }
            What::Nothing => {}
        }
    }
}

/// What of a line somebody copies.
pub fn plain(text: &str) -> String {
    text.replace(OBJECT, "")
}
