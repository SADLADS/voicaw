//! What a line in the message box looks like: markdown as it will show, and what isn't text.

use std::ops::Range;

use gpui::{App, Div, FontWeight, Pixels, div, img, prelude::*, px, size};
use voicaw_client::{
    dates::Dates,
    editor::{
        Content, Object as Kind,
        preview::{Block, Line, Style},
    },
    theme::Colours,
};

use crate::{
    clock::now,
    look::Looks,
    message_box::Around,
    rich_text::{Backdrop, Baseline, Look, Object, Paragraph, RichText},
    ui::{colour, text},
};

/// A little bigger than messages.
pub const FONT_SIZE: Pixels = px(16.);
pub const LINE_HEIGHT: Pixels = px(24.);
/// Code and attachments are a little smaller.
const SMALL: f32 = 0.9;

/// The text of one line (`range` of the content), with its markdown. `composing`: the part of it an
/// input method hasn't finished, underlined.
pub fn paragraph(
    content: &Content,
    range: Range<usize>,
    line: &Line,
    composing: Option<Range<usize>>,
    (font_size, height): (Pixels, Pixels),
    colours: &Colours,
) -> Paragraph {
    let text = &content.text()[range];
    let mut plain = Look::plain(font_size, colour(colours.fg));
    let mut line_height = height;
    if let Some(Block::Code { .. }) = line.block {
        plain = Look { size: font_size * SMALL, code: true, ..plain };
        line_height *= SMALL;
    }
    let mut cuts = vec![0, text.len()];
    cuts.extend(line.spans.iter().flat_map(|(range, _)| [range.start, range.end]));
    cuts.extend(composing.iter().flat_map(|range| [range.start, range.end]));
    cuts.sort_unstable();
    cuts.dedup();
    let mut looks = Vec::with_capacity(cuts.len());
    for cut in cuts.windows(2) {
        let mut look = plain;
        let spans = line.spans.iter().filter(|(range, _)| range.contains(&cut[0]));
        for (_, style) in spans.clone() {
            match style {
                Style::Bold => look.weight = FontWeight::BOLD,
                Style::Italic => look.italic = true,
                Style::Underline => look.underline = true,
                Style::Strike => look.strike = true,
                Style::Code => look = Look { size: font_size * SMALL, code: true, ..look },
                Style::Spoiler | Style::Syntax => {}
            }
        }
        // Lines under and through the words around a marker go on through it.
        if spans.clone().any(|(_, style)| *style == Style::Syntax) {
            look = Look {
                colour: colour(colours.fg_muted),
                weight: FontWeight::NORMAL,
                italic: false,
                ..look
            };
        }
        look.underline |= composing.as_ref().is_some_and(|range| range.contains(&cut[0]));
        looks.push((cut[1], look));
    }
    let backdrops = line.spans.iter().filter_map(|(range, style)| {
        let (of, radius, padding) = match style {
            Style::Spoiler => (colours.bg_base, 3., (0., 0.)),
            Style::Code => (colours.bg_elevated_hover, 4., (3., 1.)),
            _ => return None,
        };
        let padding = size(px(padding.0), px(padding.1));
        Some(Backdrop { range: range.clone(), colour: colour(of), radius: px(radius), padding })
    });
    let backdrops = backdrops.filter(|one| !one.range.is_empty()).collect();
    Paragraph::new(text.to_owned().into(), plain, looks, backdrops, line_height)
}

/// Room at the top and bottom of a code block.
const CODE_EDGE: Pixels = px(2.);

/// How far down in its line the text is: a code block's first line has an edge above it.
pub fn room_above(block: Option<Block>) -> Pixels {
    match block {
        Some(Block::Code { starts: true, .. }) => CODE_EDGE + px(1.),
        _ => px(0.),
    }
}

/// One line of the box: its text, in its code block or quote.
pub fn line(text: RichText, block: Option<Block>, colours: &Colours) -> Div {
    let line = div().child(text);
    let edge = px(4.);
    match block {
        None => line,
        Some(Block::Quote) => {
            line.pl(px(8.)).border_l(px(3.)).border_color(colour(colours.border_light))
        }
        Some(Block::Code { starts, ends }) => line
            .px(px(8.))
            .bg(colour(colours.bg_subtle))
            .border_x_1()
            .border_color(colour(colours.border_dark))
            .when(starts, |line| line.pt(CODE_EDGE).border_t_1().rounded_t(edge))
            .when(ends, |line| line.pb(CODE_EDGE).border_b_1().rounded_b(edge)),
    }
}

/// What an object is in words: what its pill says.
pub fn called(object: &Kind, dates: Dates) -> String {
    match object {
        Kind::Attachment { name, .. } | Kind::SentAttachment { name, .. } => {
            format!("📎 {}", if name.is_empty() { "attachment" } else { name })
        }
        Kind::CustomEmoji { name, .. } => format!(":{name}:"),
        Kind::Person { name, .. } | Kind::Role { name, .. } => format!("@{name}"),
        Kind::Channel { name, .. } => format!("#{name}"),
        Kind::Time { unix, style } => {
            dates.timestamp(unix.parse().unwrap_or_default(), *style, now())
        }
    }
}

pub fn object(object: &Kind, colours: &Colours, around: &dyn Around, cx: &App) -> Object {
    let accent = (colour(colours.accent_text), colour(colours.accent_soft));
    let label = called(object, cx.dates());
    let ((words, behind), weight) = match object {
        Kind::Attachment { .. } | Kind::SentAttachment { .. } => {
            return attachment(label, colours, cx);
        }
        Kind::CustomEmoji { id, .. } => {
            let image = img(around.emoji(id, FONT_SIZE * 1.375))
                .size(FONT_SIZE * 1.375)
                .mx(FONT_SIZE * 0.05);
            return Object {
                element: image.into_any_element(),
                below: FONT_SIZE * 0.3,
                middle: None,
            };
        }
        Kind::Person { .. } | Kind::Channel { .. } => (accent, FontWeight::MEDIUM),
        Kind::Role { colour: role, .. } => {
            let role = role.map(|role| (colour(role), colour(role).opacity(0.18)));
            (role.unwrap_or(accent), FontWeight::MEDIUM)
        }
        Kind::Time { .. } => {
            let words = colour(colours.fg);
            ((words, words.opacity(0.1)), FontWeight::NORMAL)
        }
    };
    let height = FONT_SIZE * 1.4;
    let pill = div()
        .px(px(2.))
        .rounded(px(3.))
        .bg(behind)
        .text_color(words)
        .font_weight(weight)
        .line_height(height)
        .whitespace_nowrap()
        .child(text(label));
    Object { element: pill.into_any_element(), below: below(height, cx), middle: None }
}

pub fn attachment(label: String, colours: &Colours, cx: &App) -> Object {
    let size = FONT_SIZE * SMALL;
    let pill = div()
        .max_w(size * 16.)
        .mx(px(1.))
        .px(px(6.))
        .rounded(px(6.))
        .bg(colour(colours.bg_elevated_hover))
        .text_color(colour(colours.fg))
        .text_size(size)
        .line_height(size * 1.5)
        .truncate()
        .child(text(label));
    // At the bottom of the row.
    Object { element: pill.into_any_element(), below: below(LINE_HEIGHT, cx), middle: None }
}

/// How far a row of the box's text goes below the baseline.
fn below(line_height: Pixels, cx: &App) -> Pixels {
    Baseline::new(&Look::plain(FONT_SIZE, gpui::black()), line_height, cx).below
}
