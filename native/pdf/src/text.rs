//! The text on a page and where it is, for selecting, copying and finding. A PDF only says where each
//! letter goes: words, lines and the order they're read in are worked out from that.

use std::ops::Range;

use icu_normalizer::DecomposingNormalizerBorrowed;
use icu_properties::CodePointMapData;
use icu_properties::props::GeneralCategory;
use serde::{Deserialize, Serialize};

/// In points from the page's top left corner.
pub type Point = (f32, f32);
/// The corners, in order: text can be at any angle.
pub type Quad = [Point; 4];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Text {
    /// In the order they're written in the file, which is nearly always the order they're read in.
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    /// From where to where along the line each `char` is.
    places: Vec<(f32, f32)>,
    from: Point,
    /// Which way it's written, of length 1.
    along: Point,
    /// How far it reaches to the right of that way, and to the left (for level text, down and up).
    across: (f32, f32),
}

/// A `char` of a line, or the end of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub line: usize,
    pub char: usize,
}

impl Line {
    /// The number of `char`s.
    pub fn length(&self) -> usize {
        self.places.len()
    }

    fn point(&self, along: f32, left: f32) -> Point {
        let (x, y) = self.along;
        (self.from.0 + x * along + y * left, self.from.1 + y * along - x * left)
    }

    /// Where these `char`s are. None for none.
    pub fn quad(&self, chars: Range<usize>) -> Option<Quad> {
        let places = self.places.get(chars)?;
        let start = places.iter().map(|place| place.0).reduce(f32::min)?;
        let end = places.iter().map(|place| place.1).reduce(f32::max)?;
        let (right, left) = self.across;
        Some([
            self.point(start, left),
            self.point(end, left),
            self.point(end, -right),
            self.point(start, -right),
        ])
    }

    /// How far along the line a point is, and how far outside it.
    fn to(&self, point: Point) -> (f32, f32) {
        let (x, y) = (point.0 - self.from.0, point.1 - self.from.1);
        let along = x * self.along.0 + y * self.along.1;
        let left = x * self.along.1 - y * self.along.0;
        let outside = |at: f32, from: f32, to: f32| (from - at).max(at - to).max(0.);
        let ends = self
            .places
            .iter()
            .fold((f32::MAX, f32::MIN), |(from, to), place| (from.min(place.0), to.max(place.1)));
        let beside = outside(left, -self.across.0, self.across.1);
        (along, outside(along, ends.0, ends.1).hypot(beside))
    }

    /// The letter nearest to a point along the line, and where its middle is.
    fn letter(&self, along: f32) -> Option<(usize, f32)> {
        let middles = self.places.iter().map(|place| (place.0 + place.1) / 2.).enumerate();
        middles.min_by(|(_, a), (_, b)| (a - along).abs().total_cmp(&(b - along).abs()))
    }

    /// The gap between letters nearest to a point along the line.
    fn gap(&self, along: f32) -> usize {
        let Some((char, middle)) = self.letter(along) else { return 0 };
        let backwards = self.text.chars().nth(char).is_some_and(is_right_to_left);
        char + usize::from((along > middle) != backwards)
    }

    fn chars(&self, chars: Range<usize>) -> String {
        self.text.chars().skip(chars.start).take(chars.len()).collect()
    }
}

impl Text {
    /// The line nearest to a point, how far along it that is, and how far outside it.
    fn line(&self, point: Point) -> Option<(usize, f32, f32)> {
        let lines = self.lines.iter().map(|line| line.to(point)).enumerate();
        let (line, (along, away)) = lines.min_by(|(_, a), (_, b)| a.1.total_cmp(&b.1))?;
        Some((line, along, away))
    }

    /// The gap between letters nearest to a point. None if there's no text.
    pub fn nearest(&self, point: Point) -> Option<Place> {
        let (line, along, _) = self.line(point)?;
        Some(Place { line, char: self.lines[line].gap(along) })
    }

    /// The letter itself that's nearest to a point.
    pub fn letter(&self, point: Point) -> Option<Place> {
        let (line, along, _) = self.line(point)?;
        Some(Place { line, char: self.lines[line].letter(along)?.0 })
    }

    /// Whether there's text at a point.
    pub fn is_at(&self, point: Point) -> bool {
        self.line(point).is_some_and(|(_, _, away)| away == 0.)
    }

    /// The `char`s of each line between two places.
    fn parts(&self, range: Range<Place>) -> impl Iterator<Item = (&Line, Range<usize>)> {
        let last = range.end.line.min(self.lines.len().saturating_sub(1));
        (range.start.line..=last).filter_map(move |i| {
            let line = self.lines.get(i)?;
            let start = if i == range.start.line { range.start.char } else { 0 };
            let end = if i == range.end.line { range.end.char } else { line.length() };
            Some((line, start..end.min(line.length()))).filter(|(_, chars)| !chars.is_empty())
        })
    }

    /// Where the text between two places is: a box for each line.
    pub fn quads(&self, range: Range<Place>) -> Vec<Quad> {
        self.parts(range).filter_map(|(line, chars)| line.quad(chars)).collect()
    }

    /// The text between two places, to copy.
    pub fn copy(&self, range: Range<Place>) -> String {
        self.parts(range).map(|(line, chars)| line.chars(chars)).collect::<Vec<_>>().join("\n")
    }
}

// ---------------------------------------------------------------- finding

/// A page's text made ready to find things in: small letters without accents, words cut at the end of
/// a line put together again.
pub struct Findable(Vec<(char, Place)>);

/// The same for what's looked for.
pub struct Wanted(Vec<char>);

/// Without capitals, accents (é is e) and the like (ﬁ is fi).
fn simpler(c: char) -> impl Iterator<Item = char> {
    const PLAIN: DecomposingNormalizerBorrowed = DecomposingNormalizerBorrowed::new_nfkd();
    // In Latin, Greek and Cyrillic: other scripts' marks make other words.
    PLAIN
        .normalize_iter(std::iter::once(c))
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c) && *c != '\u{ad}')
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
}

/// Chinese, Japanese: written without spaces, so a line's end isn't one.
fn has_no_spaces(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff9f}' | '\u{20000}'..='\u{3ffff}')
}

impl Wanted {
    /// None if there's nothing to look for.
    pub fn new(text: &str) -> Option<Self> {
        let mut chars: Vec<char> = text.trim().chars().flat_map(simpler).collect();
        chars.dedup_by(|a, b| *a == ' ' && *b == ' ');
        Some(Self(chars)).filter(|wanted| !wanted.0.is_empty())
    }
}

fn line_end(before: usize, text: &Text) -> Option<char> {
    text.lines.get(before.checked_sub(1)?)?.text.chars().next_back()
}

impl Findable {
    pub fn new(text: &Text) -> Self {
        let mut all: Vec<(char, Place)> = Vec::new();
        for (i, line) in text.lines.iter().enumerate() {
            let next = line.text.chars().next();
            let mut before = all.iter().rev().map(|(c, _)| *c);
            let (last, last_but_one) = (before.next(), before.next());
            if line_end(i, text) == Some('\u{ad}') {
                // Cut there, and the hyphen isn't one otherwise.
            } else if last == Some('-')
                && last_but_one.is_some_and(char::is_alphabetic)
                && next.is_some_and(char::is_lowercase)
            {
                all.pop();
            } else if last.is_some_and(|last| last != ' ' && !has_no_spaces(last))
                || (last.is_some() && next.is_some_and(|next| !has_no_spaces(next)))
            {
                all.push((' ', Place { line: i, char: 0 }));
            }
            for (char, c) in line.text.chars().enumerate() {
                all.extend(simpler(c).map(|c| (c, Place { line: i, char })));
            }
        }
        all.dedup_by(|a, b| a.0 == ' ' && b.0 == ' ');
        Self(all)
    }

    /// Everywhere it is, in order.
    pub fn find(&self, wanted: &Wanted) -> Vec<Range<Place>> {
        let (all, wanted) = (&self.0, &wanted.0);
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(here) = all.get(at..at + wanted.len()) {
            if here.iter().zip(wanted).all(|((c, _), wanted)| c == wanted) {
                let last = here[here.len() - 1].1;
                found.push(here[0].1..Place { char: last.char + 1, ..last });
                at += wanted.len();
            } else {
                at += 1;
            }
        }
        found
    }
}

// ---------------------------------------------------------------- putting it together

/// One letter (or a few drawn as one) as the PDF gives it.
pub(crate) struct Letter {
    pub text: String,
    pub from: Point,
    /// Which way the text goes, of length 1.
    pub along: Point,
    pub width: f32,
    /// The height of the font.
    pub size: f32,
    /// The same along the line: a font can be squeezed or stretched.
    pub em: f32,
    /// Written downwards, as Japanese can be.
    pub vertical: bool,
}

/// Lines while they're being put together.
#[derive(Default)]
pub(crate) struct Writing {
    lines: Vec<Unfinished>,
    /// Accents and vowel marks, until the letter after them says which one they're on.
    marks: Vec<Letter>,
}

struct Unfinished {
    letters: Vec<Part>,
    from: Point,
    along: Point,
    size: f32,
    em: f32,
    vertical: bool,
}

struct Part {
    text: String,
    start: f32,
    end: f32,
    /// A space that isn't in the file, only a gap this wide.
    gap: Option<f32>,
}

fn is_mark(c: char) -> bool {
    CodePointMapData::<GeneralCategory>::new().get(c) == GeneralCategory::NonspacingMark
}

fn is_right_to_left(c: char) -> bool {
    match c {
        // Numbers are read from the left there too.
        '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}' => false,
        _ => {
            matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
        }
    }
}

impl Part {
    fn is_space(&self) -> bool {
        self.text == " "
    }

    fn is_backwards(&self) -> bool {
        self.text.chars().any(is_right_to_left)
    }

    fn is_forwards(&self) -> bool {
        !self.is_backwards() && self.text.chars().any(char::is_alphanumeric)
    }
}

/// In widths of the font: a gap this wide is a space, this wide another column, and one this narrow is
/// nothing, even with a space in it.
const SPACE: f32 = 0.15;
const COLUMN: f32 = 3.;
const NOTHING: f32 = 0.01;
/// Letters spaced out evenly by up to this are still words.
const SPACED_OUT: f32 = 0.6;
/// In heights: this far off the line is another line.
const OFF: f32 = 0.45;
/// The same letter again this near (in its widths) is only to make it bolder.
const BOLDER: f32 = 0.3;

impl Unfinished {
    /// Adds the letter if it goes on from the last one.
    fn add(&mut self, letter: &Letter) -> bool {
        let Some(last) = self.letters.iter().rev().find(|part| !part.is_space()) else {
            return false;
        };
        let em = self.em.max(letter.em);
        let (x, y) = (letter.from.0 - self.from.0, letter.from.1 - self.from.1);
        let start = x * self.along.0 + y * self.along.1;
        let off = x * self.along.1 - y * self.along.0;
        let same_way = letter.along.0 * self.along.0 + letter.along.1 * self.along.1 > 0.999;
        if !same_way
            || letter.vertical != self.vertical
            || off.abs() > OFF * self.size.max(letter.size)
        {
            return false;
        }
        let end = start + letter.width;
        let is_space = letter.text == " ";
        if last.text == letter.text && (start - last.start).abs() < BOLDER * letter.width {
            return true;
        }
        // Right-to-left text may be written that way round in the file too.
        let backwards = start < last.start
            && (is_space && last.is_backwards() || letter.text.chars().any(is_right_to_left));
        let gap = if backwards { last.start - end } else { start - last.end };
        if !(-0.5 * em..COLUMN * em).contains(&gap) {
            // A space is as wide as it likes.
            return is_space && gap < 0.;
        }
        let between = if backwards { (end, last.start) } else { (last.end, start) };
        let after_space = self.letters.last().is_some_and(Part::is_space);
        if is_space {
            if !after_space {
                self.letters.push(Part { text: " ".into(), start, end, gap: None });
            }
            return true;
        }
        if after_space {
            // It goes as far as the letters do, and isn't one if they touch.
            if gap < NOTHING * em {
                self.letters.pop();
            } else if let Some(space) = self.letters.last_mut() {
                (space.start, space.end) = between;
            }
        } else if gap > SPACE * self.em.min(letter.em) {
            let (start, end) = between;
            self.letters.push(Part { text: " ".into(), start, end, gap: Some(gap) });
        }
        self.letters.push(Part { text: letter.text.clone(), start, end, gap: None });
        self.size = self.size.max(letter.size);
        self.em = em;
        true
    }

    /// L I K E  T H I S: the gaps between the letters aren't spaces, only the wider ones are.
    fn close_up(&mut self) {
        let mut gaps: Vec<f32> = Vec::new();
        for (part, next) in self.letters.iter().zip(self.letters.iter().skip(1)) {
            if let Some(gap) = part.gap {
                gaps.push(gap);
            } else if !part.is_space() && !next.is_space() {
                gaps.push(0.);
            }
        }
        gaps.sort_by(f32::total_cmp);
        // Nearly all of them, or it's a formula or a table.
        let (Some(narrow), Some(usual)) = (gaps.get(gaps.len() / 5), gaps.get(gaps.len() / 2))
        else {
            return;
        };
        if gaps.len() >= 4 && *narrow > SPACE * self.em && *usual < SPACED_OUT * self.em {
            let widest = usual + SPACE * self.em;
            self.letters.retain(|part| part.gap.is_none_or(|gap| gap > widest));
        }
    }

    /// Text read from the right, written into the file from the left: turned round, so it can be read.
    fn turn_round(&mut self) {
        let mut backwards = self.letters.iter().filter(|part| part.is_backwards());
        let Some(first) = backwards.next() else { return };
        let mut last = first.start;
        let from_the_left = backwards.fold(0, |sum, part| {
            let step = if part.start > last { 1 } else { -1 };
            last = part.start;
            sum + step
        });
        if from_the_left <= 0 {
            return;
        }
        // The line's own way is what it starts and ends with, or else what there's more of. What goes
        // the other way is in pieces.
        let ways = || self.letters.iter().filter(|part| part.is_backwards() || part.is_forwards());
        let ends =
            [ways().next(), ways().next_back()].map(|end| end.is_some_and(Part::is_backwards));
        let backwards = ways().filter(|part| part.is_backwards()).count();
        let mostly = if ends[0] == ends[1] { ends[0] } else { backwards * 2 > ways().count() };
        let of_the_other: fn(&Part) -> bool =
            if mostly { Part::is_forwards } else { Part::is_backwards };
        let of_the_line: fn(&Part) -> bool =
            if mostly { Part::is_backwards } else { Part::is_forwards };
        if mostly {
            self.letters.reverse();
        }
        let mut at = 0;
        while at < self.letters.len() {
            if !of_the_other(&self.letters[at]) {
                at += 1;
                continue;
            }
            let rest = &self.letters[at..];
            let until = rest.iter().position(of_the_line).unwrap_or(rest.len());
            let length = rest[..until].iter().rposition(of_the_other).unwrap_or(0) + 1;
            self.letters[at..at + length].reverse();
            at += length;
        }
    }

    fn finish(mut self) -> Option<Line> {
        while self.letters.last().is_some_and(Part::is_space) {
            self.letters.pop();
        }
        self.close_up();
        self.turn_round();
        let mut line = Line {
            text: String::new(),
            places: Vec::new(),
            from: self.from,
            along: self.along,
            across: if self.vertical {
                (self.size / 2., self.size / 2.)
            } else {
                (0.25 * self.size, 0.85 * self.size)
            },
        };
        for part in &self.letters {
            let chars = part.text.chars().count() as f32;
            let width = (part.end - part.start) / chars;
            let backwards = part.is_backwards();
            for (i, c) in part.text.chars().enumerate() {
                let i = i as f32;
                let start = part.start + width * if backwards { chars - 1. - i } else { i };
                line.text.push(c);
                line.places.push((start, start + width));
            }
        }
        Some(line).filter(|line| !line.text.is_empty())
    }
}

impl Writing {
    pub(crate) fn add(&mut self, mut letter: Letter) {
        let Letter { from, along, width, size, em, .. } = letter;
        let numbers = [from.0, from.1, along.0, along.1, width, size, em];
        let sensible = numbers.iter().all(|number| number.is_finite()) && size > 0. && em > 0.;
        if letter.text.is_empty() || !sensible {
            return;
        }
        if letter.text.chars().all(is_mark) {
            self.marks.push(letter);
            return;
        }
        if letter.text.chars().all(|c| c.is_whitespace() || c.is_control()) {
            letter.text = " ".into();
        }
        letter.width = width.max(0.);
        for mark in std::mem::take(&mut self.marks) {
            let (x, y) = (mark.from.0 - from.0, mark.from.1 - from.1);
            let at = x * along.0 + y * along.1;
            // One drawn after its letter can be where the next one starts.
            if (0.05 * em..letter.width).contains(&at) && letter.text != " " {
                letter.text.push_str(&mark.text);
            } else {
                self.put_on_last(&mark);
            }
        }
        if self.lines.last_mut().is_some_and(|line| line.add(&letter)) || letter.text == " " {
            return;
        }
        let first = Part { text: letter.text, start: 0., end: letter.width, gap: None };
        let vertical = letter.vertical;
        self.lines.push(Unfinished { letters: vec![first], from, along, size, em, vertical });
    }

    fn put_on_last(&mut self, mark: &Letter) {
        let letters = self.lines.last_mut().map(|line| &mut line.letters);
        let last = letters.and_then(|letters| letters.iter_mut().rfind(|part| !part.is_space()));
        if let Some(last) = last {
            last.text.push_str(&mark.text);
        }
    }

    pub(crate) fn finish(mut self) -> Text {
        for mark in std::mem::take(&mut self.marks) {
            self.put_on_last(&mark);
        }
        Text { lines: self.lines.into_iter().filter_map(Unfinished::finish).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters 10 high and 5 wide from `x`, on a level line.
    fn write(writing: &mut Writing, text: &str, x: f32, y: f32) {
        for (i, c) in text.chars().enumerate() {
            writing.add(Letter {
                text: c.into(),
                from: (x + 5. * i as f32, y),
                along: (1., 0.),
                width: 5.,
                size: 10.,
                em: 10.,
                vertical: false,
            });
        }
    }

    fn text(parts: &[(&str, f32, f32)]) -> Text {
        let mut writing = Writing::default();
        parts.iter().for_each(|(text, x, y)| write(&mut writing, text, *x, *y));
        writing.finish()
    }

    fn lines(text: &Text) -> Vec<&str> {
        text.lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn letters_make_words_and_lines() {
        let words = text(&[
            ("two", 0., 0.),
            ("words", 18., 0.),
            ("a column", 100., 0.),
            ("below", 0., 12.),
        ]);
        assert_eq!(lines(&words), ["two words", "a column", "below"]);
        // Kerned, raised a little, spaces at the ends, bolder by being written twice.
        assert_eq!(lines(&text(&[("AV", 0., 0.), ("AV", 9., 0.)])), ["AVAV"]);
        assert_eq!(lines(&text(&[("x", 0., 0.), ("2", 5., -4.)])), ["x2"]);
        assert_eq!(lines(&text(&[("  in  ", 0., 0.), ("  ", 0., 20.)])), ["in"]);
        assert_eq!(lines(&text(&[("b", 0., 0.), ("b", 0.4, 0.), ("b", 5., 0.)])), ["bb"]);
        // Letters spaced out, and a space that reaches over the next letter.
        let spaced: Vec<_> =
            "SPACEDOUT".chars().zip([0., 8., 16., 24., 32., 40., 54., 62., 70.]).collect();
        let mut writing = Writing::default();
        spaced.iter().for_each(|(c, x)| write(&mut writing, c.encode_utf8(&mut [0; 4]), *x, 0.));
        assert_eq!(lines(&writing.finish()), ["SPACED OUT"]);
        let formula =
            [("a2", 0., 0.), ("+", 13., 0.), ("b2", 21., 0.), ("=", 34., 0.), ("c2", 42., 0.)];
        assert_eq!(lines(&text(&formula)), ["a2 + b2 = c2"]);
        assert_eq!(lines(&text(&[("a     ", 0., 0.), ("b", 5., 0.), ("c", 12., 0.)])), ["ab c"]);
    }

    #[test]
    fn marks_go_on_their_letter() {
        let mark = |writing: &mut Writing, text: &str, x: f32| {
            writing.add(Letter {
                text: text.into(),
                from: (x, 1.),
                along: (1., 0.),
                width: 0.,
                size: 10.,
                em: 10.,
                vertical: false,
            });
        };
        // After it, at its end; before it, inside it, from the left.
        let mut writing = Writing::default();
        write(&mut writing, "e", 0., 0.);
        mark(&mut writing, "\u{301}", 5.);
        write(&mut writing, "t", 5., 0.);
        assert_eq!(lines(&writing.finish()), ["e\u{301}t"]);
        let mut writing = Writing::default();
        mark(&mut writing, "\u{650}", 2.);
        write(&mut writing, "م", 0., 0.);
        mark(&mut writing, "\u{652}", 7.);
        write(&mut writing, "س", 5., 0.);
        assert_eq!(lines(&writing.finish()), ["س\u{652}م\u{650}"]);
    }

    #[test]
    fn right_to_left_is_put_in_reading_order() {
        // As most programs write it, letter after letter from the left; and as others do.
        assert_eq!(lines(&text(&[("םולש", 0., 0.)])), ["שלום"]);
        assert_eq!(lines(&text(&[("םלוע םולש", 0., 0.)])), ["שלום עולם"]);
        assert_eq!(
            lines(&text(&[("ש", 15., 0.), ("ל", 10., 0.), ("ו", 5., 0.), ("ם", 0., 0.)])),
            ["שלום"]
        );
        // With a number and a name in it, and as a word in English.
        assert_eq!(lines(&text(&[("Bob 123 םלוע םולש", 0., 0.)])), ["שלום עולם Bob 123"]);
        assert_eq!(lines(&text(&[("say םלוע םולש now", 0., 0.)])), ["say שלום עולם now"]);
    }

    #[test]
    fn selects_between_two_points() {
        let text = text(&[("Hello there", 0., 10.), ("all", 0., 22.)]);
        let (from, to) = (text.nearest((31., 8.)).unwrap(), text.nearest((9., 30.)).unwrap());
        assert_eq!((from, to), (Place { line: 0, char: 6 }, Place { line: 1, char: 2 }));
        assert_eq!(text.copy(from..to), "there\nal");
        assert_eq!(
            text.quads(from..to),
            [
                [(30., 1.5), (55., 1.5), (55., 12.5), (30., 12.5)],
                [(0., 13.5), (10., 13.5), (10., 24.5), (0., 24.5)],
            ]
        );
        assert_eq!(text.nearest((1000., 9.)), Some(Place { line: 0, char: 11 }));
        assert!(text.quads(from..from).is_empty());
        assert_eq!(Text::default().nearest((0., 0.)), None);
    }

    #[test]
    fn selects_text_at_an_angle() {
        let mut writing = Writing::default();
        for (i, c) in "up".chars().enumerate() {
            writing.add(Letter {
                text: c.into(),
                from: (50., 100. - 5. * i as f32),
                along: (0., -1.),
                width: 5.,
                size: 10.,
                em: 10.,
                vertical: false,
            });
        }
        let text = writing.finish();
        assert_eq!(lines(&text), ["up"]);
        assert_eq!(
            text.lines[0].quad(1..2),
            Some([(41.5, 95.), (41.5, 90.), (52.5, 90.), (52.5, 95.)])
        );
        assert_eq!(text.nearest((48., 89.)), Some(Place { line: 0, char: 2 }));
    }

    fn found(text: &Text, wanted: &str) -> Vec<String> {
        let found = Findable::new(text).find(&Wanted::new(wanted).unwrap());
        found.into_iter().map(|range| text.copy(range)).collect()
    }

    #[test]
    fn finds_as_people_type() {
        let text = text(&[
            ("The Café ﬁnds a hyphen-", 0., 0.),
            ("ated word, and the last", 0., 12.),
            ("CAFE of all. 日本", 0., 24.),
            ("語 well-", 0., 36.),
            ("Known", 0., 48.),
        ]);
        assert_eq!(found(&text, "cafe"), ["Café", "CAFE"]);
        assert_eq!(found(&text, "CAFÉ  finds "), ["Café ﬁnds"]);
        assert_eq!(found(&text, "hyphenated"), ["hyphen-\nated"]);
        assert_eq!(found(&text, "last cafe"), ["last\nCAFE"]);
        assert_eq!(
            found(&super::tests::text(&[("soft\u{ad}", 0., 0.), ("ly", 0., 12.)]), "softly").len(),
            1
        );
        assert_eq!(found(&text, "日本語"), ["日本\n語"]);
        assert_eq!(found(&text, "well- known"), ["well-\nKnown"]);
        assert_eq!(found(&text, "l").len(), 5);
        assert!(found(&text, "nowhere").is_empty());
        assert!(Wanted::new("  ").is_none());
    }
}
