//! From the parser's tree to ours, with what today's app changes in it (`remarkDiscord.js`, `remark-emoji`).

use std::sync::{Arc, LazyLock};

use markdown::mdast;
use regex::Regex;

use super::addresses;
use super::pieces::{self, plain};
use super::{Block, Link, Seen};
use crate::emoji;

/// Something in a line, with what it's in around it.
pub enum Node {
    Text(String),
    /// As it was typed, whatever's in it.
    Html(String),
    Break,
    Code {
        text: String,
        start: usize,
        end: usize,
    },
    Attached {
        address: String,
        name: String,
    },
    Link(Arc<Link>, Vec<Node>),
    Marked(Mark, Vec<Node>),
}

#[derive(Clone, Copy)]
pub enum Mark {
    Bold,
    Italic,
    Struck,
    Underlined,
    Spoiler,
}

impl Node {
    pub fn link(to: &str, title: Option<String>, inside: Vec<Self>) -> Self {
        Self::Link(Link { address: address(to), title }.into(), inside)
    }
}

/// What it's directly in.
#[derive(Clone, Copy, PartialEq)]
enum Inside {
    Message,
    Quote,
    Item,
}

struct Reader<'a> {
    seen: &'a Seen,
    spoilers: &'a mut u16,
}

pub fn blocks(root: mdast::Node, seen: &Seen, spoilers: &mut u16) -> Vec<Block> {
    let mdast::Node::Root(root) = root else { return Vec::new() };
    Reader { seen, spoilers }.blocks(root.children, Inside::Message)
}

fn place(node: &mdast::Node) -> (usize, usize) {
    node.position().map_or((0, 0), |at| (at.start.offset, at.end.offset))
}

impl Reader<'_> {
    fn blocks(&mut self, nodes: Vec<mdast::Node>, inside: Inside) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut before = None;
        for node in nodes {
            let (start, end) = place(&node);
            if inside != Inside::Item
                && let Some(before) = before
            {
                let lines = self.seen.between(before, start).matches('\n').count();
                blocks.extend((1..lines).map(|_| Block::Blank));
            }
            // The parser has a list end after the empty lines that follow it.
            before = Some(match node {
                mdast::Node::List(_) => self.seen.between(0, end).trim_end().len(),
                _ => end,
            });
            self.block(node, inside, &mut blocks);
        }
        blocks
    }

    fn block(&mut self, node: mdast::Node, inside: Inside, blocks: &mut Vec<Block>) {
        let (start, end) = place(&node);
        match node {
            mdast::Node::Paragraph(paragraph) => {
                let line = self.nodes(paragraph.children, false);
                self.paragraph(line, inside, blocks);
            }
            mdast::Node::Heading(heading) => {
                let mut line = self.nodes(heading.children, false);
                if heading.depth <= 3 {
                    blocks.push(Block::Heading(heading.depth, self.line(line)));
                } else {
                    let marks = "#".repeat(heading.depth.into());
                    line.insert(0, Node::Text(format!("{marks} ")));
                    self.paragraph(line, inside, blocks);
                }
            }
            mdast::Node::Blockquote(quote) => {
                blocks.push(Block::Quote(self.blocks(quote.children, Inside::Quote)));
            }
            mdast::Node::List(list) => {
                let items = list.children.into_iter().filter_map(|item| match item {
                    mdast::Node::ListItem(item) => Some(self.blocks(item.children, Inside::Item)),
                    _ => None,
                });
                let items = items.collect();
                blocks.push(Block::List { first: list.start.filter(|_| list.ordered), items });
            }
            mdast::Node::Code(code) => {
                let typed = self.seen.between(start, end);
                let text = self.seen.written(&closed(typed, code.value));
                let language = code.lang.as_deref().and_then(|lang| lang.split_whitespace().next());
                blocks
                    .push(Block::Code { language: language.map(|it| self.seen.written(it)), text });
            }
            mdast::Node::Html(html) => {
                // Outside a list its lines are one.
                let text = match inside {
                    Inside::Item => self.seen.written(&html.value),
                    _ => one_line(self.seen.written(&html.value).trim()),
                };
                blocks.push(Block::Paragraph(vec![plain(text)]));
            }
            // Everything else is only read if it's asked for (`options`).
            _ => {}
        }
    }

    /// A paragraph, or what's between and around the code blocks in it: ``` makes one however it's typed.
    fn paragraph(&mut self, line: Vec<Node>, inside: Inside, blocks: &mut Vec<Block>) {
        let is_block = |node: &Node| match node {
            Node::Code { text, start, end } => {
                !text.trim().is_empty() && self.seen.between(*start, *end).starts_with("```")
            }
            _ => false,
        };
        if !line.iter().any(is_block) {
            blocks.push(Block::Paragraph(self.line(line)));
            return;
        }
        let mut between = Vec::new();
        for node in line {
            match node {
                Node::Code { text, start, end }
                    if is_block(&Node::Code { text: text.clone(), start, end }) =>
                {
                    self.between(std::mem::take(&mut between), blocks);
                    // The parser made its line breaks spaces. In quotes and lists lines have beginnings that aren't
                    // the code's, so there they stay spaces.
                    let typed = (inside == Inside::Message).then(|| self.seen.between(start, end));
                    let text = typed.map_or(text, |typed| {
                        let typed = typed.trim_matches('`');
                        let typed = typed.strip_prefix('\n').unwrap_or(typed);
                        self.seen.written(typed.strip_suffix('\n').unwrap_or(typed))
                    });
                    blocks.push(Block::Code { language: None, text });
                }
                node => between.push(node),
            }
        }
        self.between(between, blocks);
    }

    fn between(&mut self, mut line: Vec<Node>, blocks: &mut Vec<Block>) {
        if let Some(Node::Text(first)) = line.first_mut() {
            *first = first.trim_start().to_owned();
        }
        if let Some(Node::Text(last)) = line.last_mut() {
            last.truncate(last.trim_end().len());
        }
        line.retain(|node| !matches!(node, Node::Text(text) if text.is_empty()));
        if !line.is_empty() {
            blocks.push(Block::Paragraph(self.line(line)));
        }
    }

    fn line(&mut self, nodes: Vec<Node>) -> super::Line {
        pieces::line(nodes, self.spoilers)
    }

    /// What's in a line, or in part of one. `is_linked`: in a link, where there are no others.
    fn nodes(&self, children: Vec<mdast::Node>, is_linked: bool) -> Vec<Node> {
        let mut nodes = Vec::new();
        for child in children {
            let is_after_bracket =
                nodes.iter().any(|node| matches!(node, Node::Text(text) if text.contains('[')));
            match (self.node(child, is_linked, is_after_bracket), nodes.last_mut()) {
                (Some(Node::Text(text)), Some(Node::Text(before))) => before.push_str(&text),
                (Some(node), _) => nodes.push(node),
                (None, _) => {}
            }
        }
        hide_spoilers(if is_linked { nodes } else { addresses::linked(nodes) })
    }

    fn node(&self, node: mdast::Node, is_linked: bool, is_after_bracket: bool) -> Option<Node> {
        let (start, end) = place(&node);
        Some(match node {
            mdast::Node::Text(text) => Node::Text(self.seen.written(&text.value)),
            mdast::Node::Html(html) => Node::Html(self.seen.written(&html.value)),
            mdast::Node::Break(_) => Node::Break,
            mdast::Node::InlineCode(code) => {
                Node::Code { text: self.seen.written(&code.value), start, end }
            }
            mdast::Node::Image(image) => Node::Attached {
                address: address(&self.seen.written(&image.url)),
                name: self.seen.written(&image.alt),
            },
            mdast::Node::Link(link) => {
                let typed = self.seen.between(start, end);
                let is_bare = !typed.starts_with(['[', '<']);
                // Of some only the address itself is a link, and after a `[` that nothing closes, today's parser
                // leaves them all: they're found in the text then.
                let is_mail = ["mailto:", "xmpp:"].iter().any(|scheme| typed.starts_with(scheme));
                let is_text = is_mail || is_after_bracket;
                if is_bare && (is_linked || is_text) {
                    Node::Text(self.seen.written(typed))
                } else {
                    let title = link.title.map(|title| self.seen.written(&title));
                    Node::link(
                        &self.seen.written(&link.url),
                        title,
                        self.nodes(link.children, true),
                    )
                }
            }
            mdast::Node::Emphasis(it) => {
                Node::Marked(Mark::Italic, self.nodes(it.children, is_linked))
            }
            mdast::Node::Delete(it) => {
                Node::Marked(Mark::Struck, self.nodes(it.children, is_linked))
            }
            mdast::Node::Strong(it) => {
                let is_under = self.seen.between(start, end).starts_with('_');
                let mark = if is_under { Mark::Underlined } else { Mark::Bold };
                Node::Marked(mark, self.nodes(it.children, is_linked))
            }
            _ => return None,
        })
    }
}

/// A code block's text that was never closed on a line of its own, as its last line ends with ```: that's its end.
fn closed(typed: &str, text: String) -> String {
    static END: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[\s>]*`{3,}\s*$").expect("a pattern"));
    if typed.rsplit('\n').next().is_some_and(|last| END.is_match(last)) {
        return text;
    }
    let trimmed = text.trim_end();
    let code = trimmed.trim_end_matches('`');
    if trimmed.len() - code.len() >= 3 { code.trim_end().to_owned() } else { text }
}

fn one_line(text: &str) -> String {
    let mut line = String::new();
    for character in text.chars() {
        match character {
            ' ' | '\t' | '\n' | '\r' if line.ends_with(' ') => {}
            ' ' | '\t' | '\n' | '\r' => line.push(' '),
            character => line.push(character),
        }
    }
    line
}

/// Puts what's between each two `||` in a spoiler. They're in the text here; between them can be anything.
fn hide_spoilers(nodes: Vec<Node>) -> Vec<Node> {
    let marks: usize = nodes
        .iter()
        .map(|node| if let Node::Text(it) = node { it.matches("||").count() } else { 0 })
        .sum();
    if marks < 2 {
        return nodes;
    }
    let mut done = Vec::new();
    // What's been read since the last `||`, once there was one.
    let mut opened: Option<Vec<Node>> = None;
    let text = |text: &str| (!text.is_empty()).then(|| Node::Text(text.to_owned()));
    for node in nodes {
        let Node::Text(all) = node else {
            opened.as_mut().unwrap_or(&mut done).push(node);
            continue;
        };
        let mut rest = all.as_str();
        while let Some((before, after)) = rest.split_once("||") {
            let mut inside = match opened.take() {
                None => {
                    done.extend(text(before));
                    opened = Some(Vec::new());
                    rest = after;
                    continue;
                }
                Some(inside) => inside,
            };
            inside.extend(text(before));
            rest = after;
            if inside.is_empty() {
                done.push(Node::Text("||||".into()));
            } else {
                done.push(Node::Marked(Mark::Spoiler, inside));
            }
        }
        opened.as_mut().unwrap_or(&mut done).extend(text(rest));
    }
    if let Some(inside) = opened {
        done.push(Node::Text("||".into()));
        done.extend(inside);
    }
    done
}

/// As an address is written, or nothing if it's of a kind that isn't opened.
fn address(typed: &str) -> String {
    let is_allowed = typed.starts_with("attachment:") && is_draft(&typed["attachment:".len()..])
        || typed.split_once(':').is_none_or(|(scheme, _)| {
            scheme.contains(['/', '?', '#'])
                || ["http", "https", "irc", "ircs", "mailto", "xmpp"]
                    .iter()
                    .any(|it| it.eq_ignore_ascii_case(scheme))
        });
    if !is_allowed {
        return String::new();
    }
    let mut written = String::with_capacity(typed.len());
    for (at, character) in typed.char_indices() {
        let is_written = || {
            let mut next = typed.as_bytes()[at + 1..].iter();
            next.next().is_some_and(u8::is_ascii_alphanumeric)
                && next.next().is_some_and(u8::is_ascii_alphanumeric)
        };
        match character {
            '%' if is_written() => written.push('%'),
            c if c.is_ascii_alphanumeric() || "!#$&'()*+,-./:;=?@_~".contains(c) => written.push(c),
            c => {
                for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                    written.push_str(&format!("%{byte:02X}"));
                }
            }
        }
    }
    written
}

/// Whether it's the number of something that's being uploaded.
fn is_draft(id: &str) -> bool {
    id.parse::<u32>().is_ok_and(|id| id > 0)
}

/// `:name:` as its emoji.
pub fn with_named_emoji(text: &str) -> Vec<String> {
    static NAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r":\+1:|:-1:|:[A-Za-z0-9_-]+:").expect("a pattern"));
    let mut parts = Vec::new();
    let (mut from, mut look) = (0, 0);
    while let Some(found) = NAME.find_at(text, look) {
        let name = &text[found.start() + 1..found.end() - 1];
        // Not somebody's own emoji of that name, `<:name:id>`.
        let is_own = text[..found.start()].ends_with('<')
            && text[found.end()..]
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .starts_with('>');
        let Some(emoji) = emoji::named(name).filter(|_| !is_own) else {
            look = found.start() + 1;
            continue;
        };
        if from < found.start() {
            parts.push(text[from..found.start()].to_owned());
        }
        parts.push(emoji.to_owned());
        (from, look) = (found.end(), found.end());
    }
    if from < text.len() {
        parts.push(text[from..].to_owned());
    }
    parts
}
