//! Bare addresses in a line's text. The parser finds most; today's app looks again in the text that's left
//! (`mdast-util-gfm-autolink-literal`), which finds those right after a mark.

use std::sync::LazyLock;

use regex::Regex;

use super::tree::Node;

pub fn linked(nodes: Vec<Node>) -> Vec<Node> {
    let nodes = nodes.into_iter().flat_map(|node| match node {
        Node::Text(text) => split(&text, web),
        node => vec![node],
    });
    let nodes = nodes.flat_map(|node| match node {
        Node::Text(text) if text.contains('@') => split(&text, mail),
        node => vec![node],
    });
    nodes.collect()
}

/// Where a link is in the text, and what it goes to.
struct Found {
    start: usize,
    end: usize,
    address: String,
}

fn split(text: &str, find: fn(&str, usize) -> Option<Found>) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut from = 0;
    while let Some(Found { start, end, address }) = find(text, from) {
        if from < start {
            nodes.push(Node::Text(text[from..start].to_owned()));
        }
        nodes.push(Node::link(&address, None, vec![Node::Text(text[start..end].to_owned())]));
        from = end;
    }
    if from == 0 || from < text.len() {
        nodes.push(Node::Text(text[from..].to_owned()));
    }
    nodes
}

/// What can be before a link: the start, a space, or punctuation and symbols (not emoji, as in JavaScript, where
/// they're two characters).
fn can_begin(text: &str, at: usize) -> bool {
    static BEFORE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[\s\x{feff}\p{P}\p{S}]$").expect("a pattern"));
    let Some(before) = text[..at].chars().next_back() else { return true };
    before.len_utf16() == 1 && BEFORE.is_match(before.encode_utf8(&mut [0; 4]))
}

fn web(text: &str, mut from: usize) -> Option<Found> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        let pattern = r"(?:([Hh][Tt][Tt][Pp][Ss]?://)([-.0-9A-Za-z_]+)|([Ww][Ww][Ww]\.[-.0-9A-Za-z_]*))[^ \t\r\n]*";
        Regex::new(pattern).expect("a pattern")
    });
    loop {
        let found = ADDRESS.captures_at(text, from)?;
        let whole = found.get_match();
        let start = whole.start();
        let domain = found.get(2).or(found.get(3))?;
        if can_begin(text, start) && is_domain(domain.as_str()) {
            let end = domain.start() + without_trail(&text[domain.start()..whole.end()]);
            if end > domain.start() {
                let scheme = if found.get(1).is_some() { "" } else { "http://" };
                return Some(Found {
                    start,
                    end,
                    address: format!("{scheme}{}", &text[start..end]),
                });
            }
        }
        from = start + 1;
    }
}

/// Its last two parts may be empty, but not of marks alone, nor have a `_`.
fn is_domain(domain: &str) -> bool {
    let is_right = |part: &str| {
        part.is_empty() || !part.contains('_') && part.contains(|c: char| c.is_ascii_alphanumeric())
    };
    domain.contains('.') && domain.rsplit('.').take(2).all(is_right)
}

/// How much of it is the address: not what ends the sentence it's in, but a `)` whose `(` is in it.
fn without_trail(address: &str) -> usize {
    let mut end = address.trim_end_matches(|c| r#"!"&'),.:;<>?]}"#.contains(c)).len();
    let opened = address[..end].matches('(').count();
    let mut closed = address[..end].matches(')').count();
    while opened > closed
        && let Some(at) = address[end..].find(')')
    {
        end += at + 1;
        closed += 1;
    }
    end
}

fn mail(text: &str, from: usize) -> Option<Found> {
    static DOMAIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[-0-9A-Za-z_]+(?:\.[-0-9A-Za-z_]+)+").expect("a pattern"));
    let is_name = |c: char| c.is_ascii_alphanumeric() || "-._+".contains(c);
    text[from..].match_indices('@').find_map(|(at, _)| {
        let at = from + at;
        let domain = DOMAIN.find(&text[at + 1..])?;
        if domain.as_str().ends_with(|c: char| c.is_ascii_digit() || c == '-' || c == '_') {
            return None;
        }
        let earliest = from + text[from..at].trim_end_matches(is_name).len();
        let start = (earliest..at)
            .find(|start| !text[..*start].ends_with('/') && can_begin(text, *start))?;
        let end = at + 1 + domain.end();
        Some(Found { start, end, address: format!("mailto:{}", &text[start..end]) })
    })
}
