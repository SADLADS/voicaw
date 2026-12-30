//! What a book's stylesheets can say here, and what an element looks like by all of them. Colours aren't among it: a
//! book has the app's (`READER_CSS` in `EpubReader.jsx`).

use std::sync::Arc;

use cssparser::{Parser, Token, match_ignore_ascii_case};

/// How the parts of `Sides` are in order.
pub const TOP: usize = 0;
pub const RIGHT: usize = 1;
pub const BOTTOM: usize = 2;
pub const LEFT: usize = 3;
pub type Sides<T> = [T; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Pixels(f32),
    /// Of the text's size.
    Em(f32),
    /// Of the size that text has in browsers.
    Rem(f32),
    /// 1 is all of what it's in.
    Part(f32),
    Auto,
}

/// What a browser's text is by itself.
const REM: f32 = 16.;

impl Length {
    pub const NONE: Self = Self::Pixels(0.);

    /// Only `Part`s and `Auto`s are left.
    fn known(self, size: f32) -> Self {
        match self {
            Self::Em(times) => Self::Pixels(times * size),
            Self::Rem(times) => Self::Pixels(times * REM),
            _ => self,
        }
    }

    /// In something that's `whole` wide.
    pub fn of(self, whole: f32) -> f32 {
        match self {
            Self::Pixels(pixels) => pixels,
            Self::Part(part) => part * whole,
            _ => 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    /// Of the text's size.
    Times(f32),
    Pixels(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Start,
    Right,
    Center,
    Justify,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Family {
    Named(String),
    Serif,
    Sans,
    Mono,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Letters {
    #[default]
    AsWritten,
    Large,
    Small,
    /// The first of each word large.
    Words,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mark {
    None,
    #[default]
    Disc,
    Circle,
    Square,
    Number,
    /// 01, 02...
    Numbers2,
    Letter,
    LargeLetter,
    Roman,
    LargeRoman,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Display {
    None,
    #[default]
    Inline,
    Block,
    Item,
    Table,
    /// Parts of one: `tr`, `td`, and `tbody` and its like.
    Row,
    Cell,
    Rows,
    Caption,
}

#[derive(Clone, Debug)]
pub enum Property {
    Size(Length),
    /// Of the size around it.
    SizeStep(f32),
    Weight(u16),
    /// 1 bolder, -1 lighter.
    WeightStep(i8),
    Italic(bool),
    Families(Arc<[Family]>),
    Line(Line),
    LineOf(Length),
    Align(Align),
    Indent(Length),
    Letters(Letters),
    KeepsSpace(bool),
    Mark(Mark),
    IsHidden(bool),
    Underline(bool),
    Strike(bool),
    /// 1 above, -1 below, 0 neither.
    Raise(i8),
    /// Where a cell's text is in it: 0 at its top, 1 at its bottom.
    Down(f32),
    /// A table's cells share the lines between them.
    IsJoined(bool),
    Display(Display),
    Margin(usize, Length),
    Padding(usize, Length),
    /// Its width, once it has a style.
    Line4(usize, Length),
    IsLined(usize, bool),
    Width(Length),
    MostWidth(Length),
    Height(Length),
}

/// How an element looks. What's in it looks like the first part of it, unless something else is said.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub size: f32,
    pub weight: u16,
    pub is_italic: bool,
    pub families: Arc<[Family]>,
    pub line: Line,
    pub align: Align,
    pub indent: Length,
    pub letters: Letters,
    /// Spaces and line breaks stay as they're written.
    pub keeps_space: bool,
    pub mark: Mark,
    pub is_hidden: bool,
    pub is_underlined: bool,
    pub is_struck: bool,
    /// How far it's above the line it's on.
    pub raised: f32,
    pub is_joined: bool,
    pub own: Own,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub display: Display,
    pub margin: Sides<Length>,
    pub padding: Sides<Length>,
    lines: Sides<(Length, bool)>,
    pub width: Length,
    pub most_width: Length,
    pub height: Length,
    pub down: Option<f32>,
}

impl Default for Own {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            margin: [Length::NONE; 4],
            padding: [Length::NONE; 4],
            lines: [(MEDIUM, false); 4],
            width: Length::Auto,
            most_width: Length::Auto,
            height: Length::Auto,
            down: None,
        }
    }
}

const MEDIUM: Length = Length::Pixels(3.);

impl Style {
    pub fn new(size: f32) -> Self {
        Self {
            size,
            weight: 400,
            is_italic: false,
            families: Arc::from([]),
            line: Line::Times(1.65),
            align: Align::Start,
            indent: Length::NONE,
            letters: Letters::AsWritten,
            keeps_space: false,
            mark: Mark::Disc,
            is_hidden: false,
            is_underlined: false,
            is_struck: false,
            raised: 0.,
            is_joined: false,
            own: Own::default(),
        }
    }

    /// Of something in it that nothing's said of.
    pub fn inside(&self) -> Self {
        Self { own: Own::default(), ..self.clone() }
    }

    /// Of something in it, by all that's said of that, what counts most last.
    pub fn with<'a>(&self, said: impl Iterator<Item = &'a Property> + Clone) -> Self {
        let mut style = self.inside();
        // Whatever else is said may be by its size.
        for property in said.clone() {
            style.size = match property {
                Property::Size(Length::Em(times) | Length::Part(times)) => self.size * times,
                Property::Size(length) => length.known(self.size).of(0.),
                Property::SizeStep(times) => self.size * times,
                _ => continue,
            };
        }
        style.size = if style.size.is_finite() { style.size.clamp(1., 400.) } else { self.size };
        let mut raise = 0;
        for property in said {
            match property {
                Property::Raise(by) => raise = *by,
                _ => style.set(property, self),
            }
        }
        style.raised += match raise {
            1 => self.size / 3.,
            -1 => -self.size / 5.,
            _ => 0.,
        };
        style
    }

    fn set(&mut self, property: &Property, around: &Self) {
        let known = |length: &Length| length.known(self.size);
        match property {
            Property::Size(_) | Property::SizeStep(_) | Property::Raise(_) => {}
            Property::Weight(weight) => self.weight = *weight,
            Property::WeightStep(by) => {
                self.weight = match (by, around.weight) {
                    (1, ..350) => 400,
                    (1, ..550) => 700,
                    (1, _) => 900,
                    (_, ..550) => 100,
                    (_, ..750) => 400,
                    _ => 700,
                };
            }
            Property::Italic(is) => self.is_italic = *is,
            Property::Families(families) => self.families = families.clone(),
            Property::Line(line) => self.line = *line,
            Property::LineOf(length) => {
                let length = match length {
                    Length::Part(times) => times * self.size,
                    _ => known(length).of(0.),
                };
                self.line = Line::Pixels(length);
            }
            Property::Align(align) => self.align = *align,
            Property::Down(down) => self.own.down = Some(*down),
            Property::IsJoined(is) => self.is_joined = *is,
            Property::Indent(length) => self.indent = known(length),
            Property::Letters(letters) => self.letters = *letters,
            Property::KeepsSpace(keeps) => self.keeps_space = *keeps,
            Property::Mark(mark) => self.mark = *mark,
            Property::IsHidden(is) => self.is_hidden = *is,
            // What's around it keeps its line.
            Property::Underline(is) => self.is_underlined = *is || around.is_underlined,
            Property::Strike(is) => self.is_struck = *is || around.is_struck,
            Property::Display(display) => self.own.display = *display,
            Property::Margin(side, length) => self.own.margin[*side] = known(length),
            Property::Padding(side, length) => self.own.padding[*side] = known(length),
            Property::Line4(side, length) => self.own.lines[*side].0 = known(length),
            Property::IsLined(side, is) => self.own.lines[*side].1 = *is,
            Property::Width(length) => self.own.width = known(length),
            Property::MostWidth(length) => self.own.most_width = known(length),
            Property::Height(length) => self.own.height = known(length),
        }
    }

    pub fn line_height(&self) -> f32 {
        match self.line {
            Line::Times(times) => times * self.size,
            Line::Pixels(pixels) => pixels,
        }
        .clamp(1., 1000.)
    }

    /// How wide the line at each side is.
    pub fn lines(&self) -> Sides<f32> {
        self.own.lines.map(|(width, is_lined)| if is_lined { width.of(0.) } else { 0. })
    }
}

type Read<T> = Result<T, ()>;

fn length(input: &mut Parser<'_>) -> Read<Length> {
    let token = input.next().map_err(drop)?;
    Ok(match token {
        Token::Number { value: 0., .. } => Length::NONE,
        Token::Percentage { unit_value, .. } => Length::Part(*unit_value),
        Token::Ident(auto) if auto.eq_ignore_ascii_case("auto") => Length::Auto,
        Token::Dimension { value, unit, .. } => {
            let value = *value;
            match_ignore_ascii_case! { unit,
                "px" => Length::Pixels(value),
                "em" => Length::Em(value),
                "ex" | "ch" => Length::Em(value / 2.),
                "rem" => Length::Rem(value),
                "pt" => Length::Pixels(value * 4. / 3.),
                "pc" => Length::Pixels(value * 16.),
                "in" => Length::Pixels(value * 96.),
                "cm" => Length::Pixels(value * 96. / 2.54),
                "mm" => Length::Pixels(value * 96. / 25.4),
                _ => return Err(()),
            }
        }
        _ => return Err(()),
    })
}

/// Not less than nothing.
fn size(input: &mut Parser<'_>) -> Read<Length> {
    match length(input)? {
        Length::Pixels(it) | Length::Em(it) | Length::Rem(it) | Length::Part(it) if it < 0. => {
            Err(())
        }
        length => Ok(length),
    }
}

fn word(input: &mut Parser<'_>) -> Read<String> {
    input.expect_ident().map(|word| word.to_ascii_lowercase()).map_err(drop)
}

/// One to four of them, for the sides they're meant for.
fn sides<T: Copy>(
    input: &mut Parser<'_>,
    one: impl Fn(&mut Parser<'_>) -> Read<T>,
) -> Read<Sides<T>> {
    let top = one(input)?;
    let mut next = |or: T| input.try_parse(&one).unwrap_or(or);
    let right = next(top);
    let bottom = next(top);
    Ok([top, right, bottom, next(right)])
}

fn line_width(input: &mut Parser<'_>) -> Read<Length> {
    if let Ok(width) = input.try_parse(size) {
        return Ok(width);
    }
    Ok(match word(input)?.as_str() {
        "thin" => Length::Pixels(1.),
        "medium" => MEDIUM,
        "thick" => Length::Pixels(5.),
        _ => return Err(()),
    })
}

fn is_lined(input: &mut Parser<'_>) -> Read<bool> {
    match word(input)?.as_str() {
        "none" | "hidden" => Ok(false),
        "solid" | "dotted" | "dashed" | "double" | "groove" | "ridge" | "inset" | "outset" => {
            Ok(true)
        }
        _ => Err(()),
    }
}

/// One side's or all: a width, a style and a colour in any order.
fn line(input: &mut Parser<'_>, sides: &[usize], said: &mut Vec<Property>) -> Read<()> {
    let (mut width, mut is_there) = (MEDIUM, false);
    while !input.is_exhausted() {
        let start = input.state();
        if matches!(input.next(), Ok(Token::Delim('!'))) {
            input.reset(&start);
            break;
        }
        input.reset(&start);
        if let Ok(it) = input.try_parse(line_width) {
            width = it;
        } else if let Ok(it) = input.try_parse(is_lined) {
            is_there = it;
        } else {
            colour(input)?;
        }
    }
    for side in sides {
        said.extend([Property::Line4(*side, width), Property::IsLined(*side, is_there)]);
    }
    Ok(())
}

/// Which one it is doesn't matter.
fn colour(input: &mut Parser<'_>) -> Read<()> {
    match input.next().map_err(drop)?.clone() {
        Token::Ident(_) | Token::Hash(_) | Token::IDHash(_) => Ok(()),
        Token::Function(name) if !name.eq_ignore_ascii_case("url") => input
            .parse_nested_block(|input| {
                while input.next().is_ok() {}
                Ok::<_, cssparser::ParseError<()>>(())
            })
            .map_err(drop),
        _ => Err(()),
    }
}

fn font_size(input: &mut Parser<'_>) -> Read<Property> {
    if let Ok(size) = input.try_parse(size) {
        return if size == Length::Auto { Err(()) } else { Ok(Property::Size(size)) };
    }
    let times = match word(input)?.as_str() {
        "larger" => return Ok(Property::SizeStep(1.2)),
        "smaller" => return Ok(Property::SizeStep(1. / 1.2)),
        "xx-small" => 0.5625,
        "x-small" => 0.625,
        "small" => 0.8125,
        "medium" => 1.,
        "large" => 1.125,
        "x-large" => 1.5,
        "xx-large" => 2.,
        "xxx-large" => 3.,
        _ => return Err(()),
    };
    Ok(Property::Size(Length::Rem(times)))
}

fn weight(input: &mut Parser<'_>) -> Read<Property> {
    if let Ok(weight) = input.try_parse(|input| input.expect_integer()) {
        let weight = u16::try_from(weight).ok().filter(|it| (1..=1000).contains(it));
        return weight.map(Property::Weight).ok_or(());
    }
    Ok(match word(input)?.as_str() {
        "normal" => Property::Weight(400),
        "bold" => Property::Weight(700),
        "bolder" => Property::WeightStep(1),
        "lighter" => Property::WeightStep(-1),
        _ => return Err(()),
    })
}

fn italic(input: &mut Parser<'_>) -> Read<bool> {
    match word(input)?.as_str() {
        "normal" => Ok(false),
        "italic" | "oblique" => Ok(true),
        _ => Err(()),
    }
}

fn families(input: &mut Parser<'_>) -> Read<Property> {
    let one = |input: &mut Parser<'_>| -> Read<Family> {
        if let Ok(name) = input.try_parse(|input| input.expect_string().cloned()) {
            return Ok(Family::Named(name.to_string()));
        }
        let mut name = input.expect_ident().map_err(drop)?.to_string();
        while let Ok(more) = input.try_parse(|input| input.expect_ident().cloned()) {
            name = format!("{name} {more}");
        }
        Ok(match name.to_ascii_lowercase().as_str() {
            "serif" | "ui-serif" => Family::Serif,
            "sans-serif" | "system-ui" | "ui-sans-serif" => Family::Sans,
            "monospace" | "ui-monospace" => Family::Mono,
            _ => Family::Named(name),
        })
    };
    let mut families = vec![one(input)?];
    while input.try_parse(|input| input.expect_comma()).is_ok() {
        families.push(one(input)?);
    }
    Ok(Property::Families(families.into()))
}

fn line_height(input: &mut Parser<'_>) -> Read<Property> {
    if let Ok(times) = input.try_parse(|input| input.expect_number()) {
        return if times < 0. { Err(()) } else { Ok(Property::Line(Line::Times(times))) };
    }
    if input.try_parse(|input| input.expect_ident_matching("normal")).is_ok() {
        return Ok(Property::Line(Line::Times(1.2)));
    }
    size(input).and_then(|size| match size {
        Length::Auto => Err(()),
        size => Ok(Property::LineOf(size)),
    })
}

/// `font`: all of it at once.
fn font(input: &mut Parser<'_>, said: &mut Vec<Property>) -> Read<()> {
    let (mut is_italic, mut heavy) = (false, Property::Weight(400));
    loop {
        let start = input.state();
        if let Ok(size) = font_size(input) {
            said.extend([Property::Italic(is_italic), heavy, size]);
            break;
        }
        input.reset(&start);
        if let Ok(it) = italic(input) {
            is_italic |= it;
            continue;
        }
        input.reset(&start);
        if let Ok(it) = weight(input) {
            heavy = it;
            continue;
        }
        input.reset(&start);
        if word(input)? != "small-caps" {
            return Err(());
        }
    }
    said.push(match input.try_parse(|input| input.expect_delim('/')) {
        Ok(()) => line_height(input)?,
        Err(_) => Property::Line(Line::Times(1.2)),
    });
    said.push(families(input)?);
    Ok(())
}

fn mark(word: &str) -> Option<Mark> {
    Some(match word {
        "none" => Mark::None,
        "disc" => Mark::Disc,
        "circle" => Mark::Circle,
        "square" => Mark::Square,
        "decimal" => Mark::Number,
        "decimal-leading-zero" => Mark::Numbers2,
        "lower-alpha" | "lower-latin" => Mark::Letter,
        "upper-alpha" | "upper-latin" => Mark::LargeLetter,
        "lower-roman" => Mark::Roman,
        "upper-roman" => Mark::LargeRoman,
        _ => return None,
    })
}

/// What a declaration says, if it's something that's known here.
pub fn properties(name: &str, input: &mut Parser<'_>, said: &mut Vec<Property>) -> Read<()> {
    const ALL: [usize; 4] = [TOP, RIGHT, BOTTOM, LEFT];
    let name = name.to_ascii_lowercase();
    let side = |name: &str| match name {
        "top" => Some(TOP),
        "right" => Some(RIGHT),
        "bottom" => Some(BOTTOM),
        "left" => Some(LEFT),
        _ => None,
    };
    let one = match name.as_str() {
        "font-size" => font_size(input)?,
        "font-weight" => weight(input)?,
        "font-style" => Property::Italic(italic(input)?),
        "font-family" => families(input)?,
        "font" => return font(input, said),
        "line-height" => line_height(input)?,
        "text-align" => Property::Align(match word(input)?.as_str() {
            "left" | "start" => Align::Start,
            "right" | "end" => Align::Right,
            "center" | "-webkit-center" => Align::Center,
            "justify" => Align::Justify,
            _ => return Err(()),
        }),
        "text-indent" => match length(input)? {
            Length::Auto => return Err(()),
            length => Property::Indent(length),
        },
        "text-transform" => Property::Letters(match word(input)?.as_str() {
            "none" => Letters::AsWritten,
            "uppercase" => Letters::Large,
            "lowercase" => Letters::Small,
            "capitalize" => Letters::Words,
            _ => return Err(()),
        }),
        "white-space" => Property::KeepsSpace(match word(input)?.as_str() {
            "normal" | "nowrap" | "pre-line" => false,
            "pre" | "pre-wrap" | "break-spaces" => true,
            _ => return Err(()),
        }),
        "visibility" => Property::IsHidden(match word(input)?.as_str() {
            "visible" => false,
            "hidden" | "collapse" => true,
            _ => return Err(()),
        }),
        "text-decoration" | "text-decoration-line" => {
            let (mut under, mut strike, mut is_any) = (false, false, false);
            while let Ok(word) = input.try_parse(word) {
                under |= word == "underline";
                strike |= word == "line-through";
                is_any = true;
            }
            said.extend([Property::Underline(under), Property::Strike(strike)]);
            return if is_any { Ok(()) } else { Err(()) };
        }
        "vertical-align" => match input.try_parse(length) {
            // How far exactly isn't kept.
            Ok(Length::Pixels(by) | Length::Em(by) | Length::Rem(by) | Length::Part(by)) => {
                Property::Raise(if by == 0. { 0 } else { by.signum() as i8 })
            }
            _ => {
                let (raise, down) = match word(input)?.as_str() {
                    "super" => (1, 0.),
                    "sub" => (-1, 0.),
                    "baseline" | "top" | "text-top" => (0, 0.),
                    "middle" => (0, 0.5),
                    "bottom" | "text-bottom" => (0, 1.),
                    _ => return Err(()),
                };
                said.push(Property::Down(down));
                Property::Raise(raise)
            }
        },
        "border-collapse" => Property::IsJoined(match word(input)?.as_str() {
            "collapse" => true,
            "separate" => false,
            _ => return Err(()),
        }),
        "display" => Property::Display(match word(input)?.as_str() {
            "none" => Display::None,
            "inline" | "contents" | "inline-block" | "inline-flex" | "ruby" | "ruby-text" => {
                Display::Inline
            }
            "block" | "flex" | "grid" | "flow-root" => Display::Block,
            "list-item" => Display::Item,
            "table" | "inline-table" => Display::Table,
            "table-row" => Display::Row,
            "table-cell" => Display::Cell,
            "table-row-group" | "table-header-group" | "table-footer-group" => Display::Rows,
            "table-caption" => Display::Caption,
            "table-column" | "table-column-group" => Display::None,
            _ => return Err(()),
        }),
        "list-style-type" => Property::Mark(mark(&word(input)?).ok_or(())?),
        "list-style" => {
            let mut found = Mark::Disc;
            while let Ok(word) = input.try_parse(word) {
                match mark(&word) {
                    Some(mark) => found = mark,
                    None if matches!(word.as_str(), "inside" | "outside") => {}
                    None => return Err(()),
                }
            }
            Property::Mark(found)
        }
        "margin" => {
            let all = sides(input, length)?;
            said.extend(ALL.map(|side| Property::Margin(side, all[side])));
            return Ok(());
        }
        "padding" => {
            let all = sides(input, size)?;
            said.extend(ALL.map(|side| Property::Padding(side, all[side])));
            return Ok(());
        }
        "border" => return line(input, &ALL, said),
        "border-width" => {
            let all = sides(input, line_width)?;
            said.extend(ALL.map(|side| Property::Line4(side, all[side])));
            return Ok(());
        }
        "border-style" => {
            let all = sides(input, is_lined)?;
            said.extend(ALL.map(|side| Property::IsLined(side, all[side])));
            return Ok(());
        }
        "width" => Property::Width(size(input)?),
        "max-width" => match input.try_parse(|input| input.expect_ident_matching("none")) {
            Ok(()) => Property::MostWidth(Length::Auto),
            Err(_) => Property::MostWidth(size(input)?),
        },
        "height" => Property::Height(size(input)?),
        _ => {
            if let Some(side) = name.strip_prefix("margin-").and_then(side) {
                Property::Margin(side, length(input)?)
            } else if let Some(side) = name.strip_prefix("padding-").and_then(side) {
                Property::Padding(side, size(input)?)
            } else {
                let rest = name.strip_prefix("border-").ok_or(())?;
                if let Some(side) = side(rest) {
                    return line(input, &[side], said);
                }
                match rest.split_once('-').map(|(at, what)| (side(at), what)) {
                    Some((Some(side), "width")) => Property::Line4(side, line_width(input)?),
                    Some((Some(side), "style")) => Property::IsLined(side, is_lined(input)?),
                    _ => return Err(()),
                }
            }
        }
    };
    said.push(one);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::sheet::style;
    use super::*;

    fn styled(around: &Style, css: &str) -> Style {
        let said = style(css);
        around.with(said.iter().map(|(property, _)| property))
    }

    #[test]
    fn sizes_are_by_what_is_around() {
        let page = Style::new(15.);
        let big = styled(&page, "margin: 1em 5% 0; font-size: 2em; text-indent: 1.5em");
        assert_eq!((big.size, big.line_height()), (30., 49.5));
        assert_eq!(
            big.own.margin,
            [Length::Pixels(30.), Length::Part(0.05), Length::NONE, Length::Part(0.05)]
        );
        assert_eq!(big.indent, Length::Pixels(45.));
        // It has the indent as it was worked out, and none of the margins.
        let inside = styled(&big, "font-size: 50%; line-height: 150%");
        assert_eq!(
            (inside.size, inside.line_height(), inside.indent),
            (15., 22.5, Length::Pixels(45.))
        );
        assert_eq!(inside.own.margin, [Length::NONE; 4]);
        assert_eq!(styled(&inside, "font-size: larger").size, 18.);
        assert_eq!(styled(&inside, "font-size: x-large").size, 24.);
        assert_eq!(styled(&inside, "font-size: 12pt").size, 16.);
        for nonsense in
            ["font-size: -2em", "font-size: 7", "font-size: calc(1em + 2px)", "font-size: 2em 3em"]
        {
            assert_eq!(styled(&page, nonsense).size, 15., "{nonsense}");
        }
        assert_eq!(styled(&page, "font-size: 99999px").size, 400.);
    }

    #[test]
    fn the_rest_is_as_its_said() {
        let page = Style::new(15.);
        let font = styled(&page, "font: italic bold 12px/2 'Some Font', New Font, serif");
        assert_eq!(
            (font.size, font.weight, font.is_italic, font.line_height()),
            (12., 700, true, 24.)
        );
        let named = |name: &str| Family::Named(name.to_owned());
        assert_eq!(*font.families, [named("Some Font"), named("New Font"), Family::Serif]);
        assert_eq!(styled(&font, "font-weight: lighter").weight, 400);
        let lined = styled(
            &page,
            "border-bottom: 1px dotted #ccc; border-left: solid rgb(1, 2, 3); border-top: 4px",
        );
        assert_eq!(lined.lines(), [0., 0., 1., 3.]);
        assert_eq!(
            styled(&page, "border: 2px solid; border-style: none solid").lines(),
            [0., 2., 0., 2.]
        );
        let under = styled(&page, "text-decoration: underline");
        assert!(styled(&under, "text-decoration: none").is_underlined);
        let above = styled(&page, "vertical-align: super; font-size: 0.8em");
        assert_eq!(above.raised, 5.);
        assert_eq!(styled(&above, "font-weight: bold").raised, 5.);
        assert_eq!(styled(&page, "list-style: square inside").mark, Mark::Square);
        assert_eq!(styled(&page, "display: none; display: nonsense").own.display, Display::None);
    }
}
