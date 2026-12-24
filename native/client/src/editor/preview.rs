//! Markdown as it's typed: the text stays exactly as typed, its markers too, but shows as the
//! message will look (client/src/editor/markdownPreview.js, whose rules these are).

use std::ops::Range;

use super::words::{is_letter_or_digit, is_space};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// A marker, dimmed.
    Syntax,
    Bold,
    Italic,
    Underline,
    Strike,
    Spoiler,
    Code,
}

/// What a whole line is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Code { starts: bool, ends: bool },
    Quote,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub block: Option<Block>,
    /// Places in the line; one may be inside another.
    pub spans: Vec<(Range<usize>, Style)>,
}

/// How each line of `text` shows.
pub fn preview(text: &str) -> Vec<Line> {
    let mut in_code = false;
    text.split('\n').map(|line| preview_line(line, &mut in_code)).collect()
}

fn preview_line(line: &str, in_code: &mut bool) -> Line {
    let indent = line.chars().take(3).take_while(|c| is_space(*c)).map(char::len_utf8).sum();
    let fence = line[indent..].starts_with("```");
    let trimmed = line.trim_end_matches(is_space);
    let last = trimmed.strip_suffix("```");
    // ```on one line``` is a whole block, which opens nothing.
    if let (false, true, Some(before)) = (*in_code, fence, last) {
        let from = indent + 3;
        if before.len() > from && !line[from..before.len()].contains('`') {
            return Line {
                block: Some(Block::Code { starts: true, ends: true }),
                spans: vec![(0..from, Style::Syntax), (before.len()..line.len(), Style::Syntax)],
            };
        }
    }
    // As in sent messages, ``` at the end of a line of code closes the block too.
    if let (true, Some(before)) = (*in_code, last) {
        let code = before.trim_end_matches(is_space);
        if !code.is_empty() && !code.ends_with('`') {
            *in_code = false;
            return Line {
                block: Some(Block::Code { starts: false, ends: true }),
                spans: vec![(before.len()..line.len(), Style::Syntax)],
            };
        }
    }
    if fence || *in_code {
        let starts = fence && !*in_code;
        *in_code ^= fence;
        let spans = if fence { vec![(0..line.len(), Style::Syntax)] } else { Vec::new() };
        return Line { block: Some(Block::Code { starts, ends: fence && !starts }), spans };
    }
    let mut shown = Line::default();
    let mut from = 0;
    if line.starts_with("> ") {
        shown.block = Some(Block::Quote);
        shown.spans.push((0..2, Style::Syntax));
        from = 2;
    }
    inline(line, from..line.len(), &mut shown.spans);
    shown
}

struct Marker {
    text: &'static str,
    style: Style,
    /// Doesn't work inside words.
    word_bound: bool,
    /// May have spaces just inside it.
    loose: bool,
}

/// Longest first, so `**` is tried before `*`.
const MARKERS: [Marker; 6] = [
    Marker { text: "**", style: Style::Bold, word_bound: false, loose: false },
    Marker { text: "__", style: Style::Underline, word_bound: true, loose: false },
    Marker { text: "~~", style: Style::Strike, word_bound: false, loose: false },
    Marker { text: "||", style: Style::Spoiler, word_bound: false, loose: true },
    Marker { text: "*", style: Style::Italic, word_bound: false, loose: false },
    Marker { text: "_", style: Style::Italic, word_bound: true, loose: false },
];

fn space_before(line: &str, at: usize) -> bool {
    line[..at].chars().next_back().is_none_or(is_space)
}

fn space_after(line: &str, at: usize) -> bool {
    line[at..].chars().next().is_none_or(is_space)
}

fn word_before(line: &str, at: usize) -> bool {
    line[..at].chars().next_back().is_some_and(is_letter_or_digit)
}

fn word_after(line: &str, at: usize) -> bool {
    line[at..].chars().next().is_some_and(is_letter_or_digit)
}

/// How many `byte`s there are from `at`.
fn run(line: &str, at: usize, to: usize, byte: u8) -> usize {
    line.as_bytes()[at..to].iter().take_while(|b| **b == byte).count()
}

/// Where the code that starts at `at` with a run of backticks ends, past its closing run.
fn code_end(line: &str, at: usize, to: usize) -> Option<usize> {
    let ticks = run(line, at, to, b'`');
    let mut i = at + ticks;
    while i < to {
        match run(line, i, to, b'`') {
            0 => i += 1,
            closing if closing == ticks => return Some(i + ticks),
            other => i += other,
        }
    }
    None
}

/// Where the marker that closes the one at `start` is. (Markers are ASCII, so walking bytes never
/// stops inside another character.)
fn close(line: &str, marker: &Marker, start: usize, to: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let length = marker.text.len();
    let inside = start + length;
    let mut i = inside + 1;
    while i + length <= to {
        match bytes[i] {
            b'\\' => i += 2,
            b'`' if code_end(line, i, to).is_some() => i = code_end(line, i, to)?,
            byte if byte == marker.text.as_bytes()[0] => {
                // A run can close an inner one too: the end of ***both*** closes * and **.
                let run = run(line, i, to, byte);
                let closes = if length == 2 { run >= 2 } else { run != 2 };
                let at = i + run - length.min(run);
                if closes
                    && at > inside
                    && (marker.loose || !space_before(line, at))
                    && !(marker.word_bound && word_after(line, at + length))
                {
                    return Some(at);
                }
                i += run;
            }
            _ => i += 1,
        }
    }
    None
}

fn inline(line: &str, range: Range<usize>, spans: &mut Vec<(Range<usize>, Style)>) {
    let bytes = line.as_bytes();
    let to = range.end;
    let mut i = range.start;
    while i < to {
        if bytes[i] == b'\\' && i + 1 < to && bytes[i + 1].is_ascii_punctuation() {
            spans.push((i..i + 1, Style::Syntax));
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            let ticks = run(line, i, to, b'`');
            let Some(end) = code_end(line, i, to) else {
                i += ticks;
                continue;
            };
            spans.push((i..i + ticks, Style::Syntax));
            spans.push((i + ticks..end - ticks, Style::Code));
            spans.push((end - ticks..end, Style::Syntax));
            i = end;
            continue;
        }
        let Some(marker) = MARKERS.iter().find(|m| bytes[i..to].starts_with(m.text.as_bytes()))
        else {
            i += 1;
            continue;
        };
        let inside = i + marker.text.len();
        let opens = (marker.loose || !space_after(line, inside))
            && !(marker.word_bound && word_before(line, i));
        let Some(closing) = opens.then(|| close(line, marker, i, to)).flatten() else {
            i = inside;
            continue;
        };
        spans.push((i..inside, Style::Syntax));
        spans.push((inside..closing, marker.style));
        inline(line, inside..closing, spans);
        i = closing + marker.text.len();
        spans.push((closing..i, Style::Syntax));
    }
}
