//! A line's nodes as pieces, each in its style, with mentions, times and emoji found in the text
//! (`rehypeMentions.js`, `rehypeTwemoji.js`).

use std::sync::LazyLock;

use regex::Regex;

use super::tree::{Mark, Node, with_named_emoji};
use super::{Line, Piece, Style, What};
use crate::emoji;

/// What a reaction is, or what's before a poll's answer: a text if it's no emoji.
pub fn as_emoji(one: &str) -> What {
    let mut line = Line::new();
    emoji(one, &Style::default(), &mut line);
    match <[Piece; 1]>::try_from(line) {
        Ok([Piece { what: what @ (What::CustomEmoji { .. } | What::Emoji { .. }), .. }]) => what,
        _ => What::Text(one.to_owned()),
    }
}

pub fn plain(text: String) -> Piece {
    Piece { what: What::Text(text), style: Style::default() }
}

pub fn line(nodes: Vec<Node>, spoilers: &mut u16) -> Line {
    let mut line = Line::new();
    add(nodes, &Style::default(), spoilers, &mut line);
    line
}

fn add(nodes: Vec<Node>, style: &Style, spoilers: &mut u16, line: &mut Line) {
    for node in nodes {
        match node {
            Node::Text(text) => {
                for part in with_named_emoji(&text) {
                    mentions(&trim_lines(&part), style, line);
                }
            }
            Node::Html(html) => push_text(&html, style, line),
            // A line break, and the one that was typed.
            Node::Break => push_text("\n\n", style, line),
            Node::Code { text, .. } => {
                push_text(
                    &text.replace('\n', " "),
                    &Style { is_code: true, ..style.clone() },
                    line,
                );
            }
            Node::Attached { address, name } => push(What::Attached { address, name }, style, line),
            Node::Link(link, inside) => {
                add(inside, &Style { link: Some(link), ..style.clone() }, spoilers, line);
            }
            Node::Marked(mark, inside) => {
                let mut style = style.clone();
                match mark {
                    Mark::Bold => style.is_bold = true,
                    Mark::Italic => style.is_italic = true,
                    Mark::Struck => style.is_struck = true,
                    Mark::Underlined => style.is_underlined = true,
                    Mark::Spoiler if style.spoiler.is_none() => {
                        *spoilers = spoilers.saturating_add(1);
                        style.spoiler = Some(*spoilers);
                    }
                    Mark::Spoiler => {}
                }
                add(inside, &style, spoilers, line);
            }
        }
    }
}

fn push(what: What, style: &Style, line: &mut Line) {
    line.push(Piece { what, style: style.clone() });
}

fn push_text(text: &str, style: &Style, line: &mut Line) {
    if text.is_empty() {
        return;
    }
    match line.last_mut() {
        Some(Piece { what: What::Text(before), style: its }) if its == style => {
            before.push_str(text)
        }
        _ => push(What::Text(text.to_owned()), style, line),
    }
}

/// Without the spaces around line breaks.
fn trim_lines(text: &str) -> String {
    let space = [' ', '\t'];
    let mut lines = text.split('\n').peekable();
    let mut trimmed = String::with_capacity(text.len());
    let mut is_first = true;
    while let Some(mut line) = lines.next() {
        if !is_first {
            trimmed.push('\n');
            line = line.trim_start_matches(space);
        }
        if lines.peek().is_some() {
            line = line.trim_end_matches(space);
        }
        trimmed.push_str(line);
        is_first = false;
    }
    trimmed
}

/// The furthest a time can be from 1970, in seconds, either way: as far as JavaScript's dates go.
pub(crate) const FURTHEST: i64 = 8_640_000_000_000;

/// Whose ids a text has, wherever in it they are.
pub fn mentioned(text: &str) -> impl Iterator<Item = &str> {
    static PERSON: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("<@([0-9]+)>").expect("a pattern"));
    PERSON.captures_iter(text).map(|found| found.extract::<1>().1[0])
}

fn mentions(text: &str, style: &Style, line: &mut Line) {
    static MENTION: LazyLock<Regex> = LazyLock::new(|| {
        let pattern = r"<@([0-9]+)>|<@&([0-9]+)>|(^|[^0-9A-Za-z_@])@(everyone|here)(?-u:\b)|<#([0-9]+)>|<t:(-?[0-9]{1,13})(?::([tTdDfFR]))?>";
        Regex::new(pattern).expect("a pattern")
    });
    let mut from = 0;
    for found in MENTION.captures_iter(text) {
        let whole = found.get_match();
        let id = |group: usize| found.get(group).map(|id| id.as_str().to_owned());
        let mut start = whole.start();
        let what = if let Some(id) = id(1) {
            What::Person(id)
        } else if let Some(id) = id(2) {
            What::Role(id)
        } else if let Some(id) = id(5) {
            What::Channel(id)
        } else if let Some(unix) = found.get(6) {
            let unix = unix.as_str().parse().ok().filter(|unix: &i64| unix.abs() <= FURTHEST);
            let Some(unix) = unix else { continue };
            What::Time { unix, style: found.get(7).and_then(|style| style.as_str().chars().next()) }
        } else {
            // It was found with what's before it.
            start += found.get(3).map_or(0, |before| before.len());
            What::Everyone(if found.get(4).is_some_and(|it| it.as_str() == "here") {
                "here"
            } else {
                "everyone"
            })
        };
        emoji(&text[from..start], style, line);
        push(what, style, line);
        from = whole.end();
    }
    emoji(&text[from..], style, line);
}

fn emoji(text: &str, style: &Style, line: &mut Line) {
    static CUSTOM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("<:([A-Za-z0-9_]{2,32}):([0-9]+)>").expect("a pattern"));
    let mut from = 0;
    for found in CUSTOM.captures_iter(text) {
        let (whole, [name, id]) = found.extract();
        let start = found.get_match().start();
        drawn(&text[from..start], style, line);
        push(What::CustomEmoji { id: id.to_owned(), name: name.to_owned() }, style, line);
        from = start + whole.len();
    }
    drawn(&text[from..], style, line);
}

fn drawn(mut text: &str, style: &Style, line: &mut Line) {
    while let Some((found, id)) = emoji::first_drawn(text) {
        push_text(&text[..found.start], style, line);
        push(What::Emoji { text: text[found.clone()].to_owned(), id }, style, line);
        text = &text[found.end..];
    }
    push_text(text, style, line);
}
