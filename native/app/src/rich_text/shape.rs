//! A paragraph's text on one endless row: its shapes, and where each character is.

use std::{collections::HashMap, ops::Range, rc::Rc};

use gpui::{
    App, Pixels, ShapedLine, SharedString, Size, StrikethroughStyle, TextRun, UnderlineStyle,
    Window, px,
};
use unicode_segmentation::UnicodeSegmentation;
use voicaw_client::{editor::OBJECT, emoji::emoji_ranges, segment::Place};

use super::Paragraph;
use crate::assets::EMOJI_FONT;

#[derive(Clone, Copy, PartialEq)]
pub struct ObjectSize {
    pub size: Size<Pixels>,
    pub below: Pixels,
}

/// The text on one endless row.
pub struct Shape {
    pub pieces: Vec<(Range<usize>, Piece)>,
    pub places: Vec<Place>,
    pub end: f32,
    pub objects: Vec<ObjectSize>,
}

pub enum Piece {
    Text(Rc<Stretch>),
    Object(usize),
}

/// Text shaped in one go, and what it was shaped from.
pub struct Stretch {
    text: SharedString,
    pub goes_back: bool,
    size: Pixels,
    pub runs: Vec<TextRun>,
    pub line: ShapedLine,
}

/// Says that what's beside it goes from right to left, and isn't seen.
const MARK: char = '\u{200f}';

impl Stretch {
    pub fn new(
        text: &str,
        goes_back: bool,
        size: Pixels,
        runs: Vec<TextRun>,
        window: &Window,
    ) -> Self {
        let text = SharedString::from(text.to_owned());
        let shape =
            |text, runs: &[TextRun]| window.text_system().shape_line(text, size, runs, None);
        let line = if goes_back {
            // Or signs alone, such as a bracket, would be the wrong way round.
            // Its lines too: `paint_lines` draws them.
            let mut marked = runs.clone();
            for run in &mut marked {
                (run.underline, run.strikethrough) = (None, None);
            }
            for run in [0, marked.len() - 1] {
                marked[run].len += MARK.len_utf8();
            }
            shape(format!("{MARK}{text}{MARK}").into(), &marked)
        } else {
            shape(text.clone(), &runs)
        };
        Self { text, goes_back, size, runs, line }
    }
}

impl Paragraph {
    /// Where the text is cut into pieces that are shaped apart.
    fn cuts(&self) -> Vec<usize> {
        let mut cuts = vec![0, self.text.len()];
        match &self.directions {
            None => self.cut_stretches(&mut cuts),
            Some(directions) => {
                // Every word apart, and the spaces after it: their order is another one on each row.
                for &at in &self.breaks {
                    cuts.extend([self.text[..at].trim_end_matches(is_space).len(), at]);
                }
                cuts.push(self.text.trim_end_matches(is_space).len());
                cuts.extend(directions.changes());
                // And every look: GPUI puts several in one text in order from the left.
                cuts.extend(self.looks.iter().map(|(end, _)| *end));
                cuts.extend(emoji_ranges(&self.text).flat_map(|one| [one.start, one.end]));
            }
        }
        for (at, object) in self.text.match_indices(OBJECT) {
            cuts.extend([at, at + object.len()]);
        }
        for pair in self.looks.windows(2) {
            if (pair[0].1.size, pair[0].1.raised) != (pair[1].1.size, pair[1].1.raised) {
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

    /// Cuts long text after spaces and between words, where it looks the same shaped apart. An edit
    /// then only changes the stretch it's in: where the others are cut is up to their own text.
    fn cut_stretches(&self, cuts: &mut Vec<usize>) {
        const SHORTEST: usize = 32;
        const LONGEST: usize = 512;
        if self.text.len() < SHORTEST * 2 {
            return;
        }
        let mut last = 0;
        for &at in &self.breaks {
            let before = &self.text.as_bytes()[last..at];
            let is_apart = before.ends_with(b" ")
                || self.text[..at].chars().next_back().is_some_and(|c| c >= '\u{e00}');
            if before.len() < SHORTEST || !is_apart {
                continue;
            }
            let ends = before[before.len() - 8..].iter();
            let ends =
                ends.fold(0_u32, |sum, byte| sum.wrapping_mul(31).wrapping_add((*byte).into()));
            if ends.is_multiple_of(8) || before.len() >= LONGEST {
                cuts.push(at);
                last = at;
            }
        }
    }

    pub fn shape(&self, objects: &[ObjectSize], window: &Window, cx: &App) -> Rc<Shape> {
        if let Some((sizes, shape)) = &self.worked.borrow().shape
            && sizes == objects
        {
            return shape.clone();
        }
        let mut shape = Shape {
            pieces: Vec::new(),
            places: Vec::with_capacity(self.text.len()),
            end: self.indent.into(),
            objects: objects.to_vec(),
        };
        let before = self.worked.borrow_mut().before.take();
        let before = before.as_ref().map(|before| before.worked.borrow());
        let before = before.as_ref().and_then(|before| before.shape.as_ref());
        let before = before.iter().flat_map(|(_, shape)| &shape.pieces);
        let before = before.filter_map(|(_, piece)| match piece {
            Piece::Text(stretch) => Some(((&*stretch.text, stretch.goes_back), stretch)),
            Piece::Object(_) => None,
        });
        let before: HashMap<_, _> = before.collect();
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
                let (size, runs) = self.runs(range.clone(), cx);
                let goes_back = self.goes_back(range.start);
                let same = |one: &&&Rc<Stretch>| one.size == size && one.runs == runs;
                let stretch = before.get(&(text, goes_back)).filter(same).map(|one| (*one).clone());
                let stretch = stretch
                    .unwrap_or_else(|| Rc::new(Stretch::new(text, goes_back, size, runs, window)));
                add_places(&mut shape, range.start, &stretch);
                shape.end += f32::from(stretch.line.width());
                shape.pieces.push((range.clone(), Piece::Text(stretch)));
            }
            shape.end += f32::from(self.padding_at(range.end, |range| range.end));
        }
        let shape = Rc::new(shape);
        let mut worked = self.worked.borrow_mut();
        worked.shape = Some((objects.to_vec(), shape.clone()));
        worked.layout = None;
        shape
    }

    /// How `range`, all of one size and without objects, looks.
    pub fn runs(&self, range: Range<usize>, cx: &App) -> (Pixels, Vec<TextRun>) {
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
        (font_size, runs)
    }

    fn goes_back(&self, at: usize) -> bool {
        self.directions.as_ref().is_some_and(|directions| directions.goes_back(at))
    }
}

impl Shape {
    pub fn x_at(&self, at: usize) -> f32 {
        let found = self.places.partition_point(|place| place.at < at);
        self.places.get(found).map_or(self.end, |place| place.x)
    }
}

pub fn is_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Where each character of a shaped text is, as people see characters.
fn add_places(shape: &mut Shape, start: usize, stretch: &Stretch) {
    let (text, line) = (&stretch.text, &stretch.line);
    if stretch.goes_back {
        add_places_back(shape, start, stretch);
        return;
    }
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

/// The same for text that goes from right to left.
fn add_places_back(shape: &mut Shape, start: usize, stretch: &Stretch) {
    let (text, width) = (&stretch.text, stretch.line.width());
    // Where in the text each glyph's letters start, and how far from the right side.
    let mut letters: Vec<(usize, Pixels)> = Vec::new();
    // In reading order, whichever the system gives.
    let glyphs = stretch.line.runs.iter().flat_map(|run| run.glyphs.iter());
    let mut glyphs: Vec<_> = glyphs.map(|glyph| (glyph.index, glyph.position.x)).collect();
    glyphs.sort_by_key(|(index, _)| *index);
    let mut left = width;
    for (index, x) in glyphs {
        // Without the marks round it.
        let at = index.checked_sub(MARK.len_utf8()).filter(|at| *at < text.len());
        if let Some(at) = at
            && letters.last().is_none_or(|(last, _)| *last < at)
        {
            letters.push((at, width - left));
        }
        left = left.min(x);
    }
    letters.push((text.len(), width));
    for pair in letters.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        // Several letters can be one glyph: then each has its share of it.
        let inside: Vec<_> =
            text.grapheme_indices(true).filter(|(at, _)| (from.0..to.0).contains(at)).collect();
        let share = (to.1 - from.1) / inside.len().max(1) as f32;
        for (i, (at, letter)) in inside.into_iter().enumerate() {
            let x = shape.end + f32::from(from.1 + share * i as f32);
            let is_space = letter.chars().all(is_space);
            shape.places.push(Place { at: start + at, x, is_space });
        }
    }
}
