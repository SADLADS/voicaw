//! What's told of between messages, as lines of text with names and what can be pressed in them: selected, copied and
//! spoken as a message's are.

use gpui::{Div, FontWeight, IntoElement, div, prelude::*, px};
use voicaw_client::dates::Moment;
use voicaw_client::formatted::{What, as_emoji};
use voicaw_client::theme::Colours;

use super::head::exactly;
use super::words::{Inline, Row, Target, Words};
use super::{Made, Texts};
use crate::assets::icon;
use crate::rich_text::{Align, Look};
use crate::ui::{colour, icon};

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Plain(String),
    /// A name, or an answer.
    Strong(String),
    Does(String, Target),
    /// Likewise, as a link.
    Link(String, Target),
    /// Before what's said.
    Icon(&'static str),
    /// One of those there are, or that somebody added, before a text.
    Emoji(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Small,
    Usual,
    /// Something to press by itself, under the others.
    Link,
    /// What came of a poll, in a box, with a cup if somebody won.
    Result {
        is_won: bool,
    },
    /// A poll's, and what's said under it.
    Question,
    Hint,
}

pub type Line = (Kind, Vec<Part>);

pub(super) fn made(lines: &[Line], texts: &Texts, colours: &Colours) -> Vec<Made> {
    let make = |(index, (kind, parts)): (usize, &Line)| {
        let words = words(*kind, parts, texts, colours);
        if let Kind::Result { is_won } = kind {
            return Made::Result(words, *is_won);
        }
        Made::Lines {
            rows: vec![words],
            margins: (
                match kind {
                    _ if index == 0 => 0.,
                    Kind::Hint => 2.,
                    _ => 4.,
                },
                0.,
            ),
            heading: None,
            is_joined: true,
        }
    };
    lines.iter().enumerate().map(make).collect()
}

fn words(kind: Kind, parts: &[Part], texts: &Texts, colours: &Colours) -> Words {
    let (size, line_height) = match kind {
        Kind::Small | Kind::Link => (13., 19.5),
        Kind::Usual | Kind::Result { .. } => (14., 21.),
        Kind::Question => (16., 26.),
        Kind::Hint => (12., 19.),
    };
    let fg = colour(colours.fg);
    let is_plain = matches!(kind, Kind::Result { .. } | Kind::Question);
    let plain = Look::plain(px(size), if is_plain { fg } else { colour(colours.fg_muted) });
    let plain =
        if kind == Kind::Question { Look { weight: FontWeight::SEMIBOLD, ..plain } } else { plain };
    let strong = if kind == Kind::Small { plain.colour } else { fg };
    let strong = Look { weight: FontWeight::BOLD, colour: strong, ..plain };
    let mut row = Row::default();
    for part in parts {
        match part {
            Part::Plain(text) => {
                row.add(text, plain);
            }
            Part::Strong(text) => {
                row.add(text, strong);
            }
            Part::Does(text, target) => {
                let underline = texts.over.as_ref() == Some(target);
                let look = Look { weight: FontWeight::SEMIBOLD, underline, ..strong };
                let range = row.add(text, look);
                row.targets.push((range, target.clone()));
            }
            Part::Link(text, target) => {
                let underline = texts.over.as_ref() == Some(target);
                let link = colour(colours.link);
                let range = row.add(text, Look { colour: link, underline, ..plain });
                row.targets.push((range, target.clone()));
            }
            Part::Icon(path) => {
                row.object(Inline::Icon(path, px(size), plain.colour), plain, false);
            }
            Part::Emoji(one) => {
                const SIDE: f32 = 18.;
                match as_emoji(one) {
                    What::CustomEmoji { id, name } => {
                        let size = px(SIDE / super::words::EMOJI);
                        let one = Inline::CustomEmoji { id, name, size, is_large: false };
                        row.object(one, plain, false);
                    }
                    What::Emoji { text, .. } => {
                        let picture_below = Some(px(3.));
                        row.add(&text, Look { size: px(SIDE), picture_below, ..plain });
                    }
                    _ => {
                        row.add(one, strong);
                    }
                }
                row.object(Inline::Gap(4.), plain, false);
            }
        }
    }
    // Those are in the middle.
    let align = if kind == Kind::Small { Align::Center } else { Align::Start };
    row.done_as(plain, px(line_height), align)
}

fn alone(row: Row, plain: Look, line_height: f32) -> Made {
    let rows = vec![row.done(plain, px(line_height))];
    Made::Lines { rows, margins: (0., 0.), heading: None, is_joined: true }
}

/// Over a message that was sent on.
pub(super) fn forwarded(label: &str, colours: &Colours) -> Made {
    const SIZE: f32 = 13.;
    let plain = Look { italic: true, ..Look::plain(px(SIZE), colour(colours.fg_muted)) };
    let mut row = Row::default();
    row.object(Inline::Icon(icon::SHARE, px(SIZE), plain.colour), plain, false);
    row.object(Inline::Gap(4.), plain, false);
    row.add(label, plain);
    alone(row, plain, 21.)
}

/// Under it: when that was, in seconds.
pub(super) fn first_sent(at: i64, texts: &Texts, colours: &Colours) -> Made {
    const SIZE: f32 = 12.;
    let plain = Look::plain(px(SIZE), colour(colours.fg_muted));
    let at = at.saturating_mul(1000);
    let mut row = Row::default();
    row.object(Inline::Gap(5.), plain, false);
    let range = row.add(&texts.dates.date_and_time(Moment::here(at)), plain);
    row.targets.push((range, Target::Hint(exactly(texts, at))));
    let mut line = alone(row, plain, 19.);
    if let Made::Lines { margins, .. } = &mut line {
        margins.0 = 2.;
    }
    line
}

/// Around what came of a poll.
pub(super) fn result(line: impl IntoElement, is_won: bool, colours: &Colours) -> Div {
    let cup = icon(icon::TROPHY).size(px(14.)).text_color(colour(colours.action_text));
    let cup = div().flex_shrink_0().w(px(17.5)).flex().justify_center().child(cup);
    let boxed = div()
        .max_w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(6.))
        .px(px(10.))
        .border_1()
        .border_color(colour(colours.border_dark))
        .rounded(px(6.))
        .bg(colour(colours.bg_subtle))
        .when(is_won, |it| it.child(cup))
        .child(div().min_w_0().child(line));
    // As wide as what's in it.
    div().flex().child(boxed)
}
