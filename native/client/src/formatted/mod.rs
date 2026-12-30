//! What a message's text looks like: today's markdown (`MessageList.jsx` and its plugins), as blocks of lines, each
//! of pieces in one style. Who and what mentions name is looked up when it's drawn, as it changes.

mod addresses;
mod pieces;
pub(crate) use pieces::FURTHEST;
pub use pieces::{as_emoji, mentioned};
#[cfg(test)]
mod tests;
mod tree;

use std::panic::catch_unwind;
use std::sync::Arc;

use markdown::{Constructs, ParseOptions};

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Paragraph(Line),
    /// An empty line somebody typed between two blocks.
    Blank,
    /// 1 is the largest, 3 the smallest.
    Heading(u8, Line),
    Quote(Vec<Block>),
    /// `first`: the first one's number, if they're numbered.
    List {
        first: Option<u32>,
        items: Vec<Vec<Block>>,
    },
    Code {
        language: Option<String>,
        text: String,
    },
}

/// Can have line breaks in it.
pub type Line = Vec<Piece>;

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub what: What,
    pub style: Style,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Text(String),
    /// By their id, as are the next three.
    Person(String),
    Role(String),
    Channel(String),
    CustomEmoji {
        id: String,
        name: String,
    },
    Emoji {
        text: String,
        id: &'static str,
    },
    /// `everyone` or `here`: a mention only if the message told them, else just text.
    Everyone(&'static str),
    Time {
        unix: i64,
        style: Option<char>,
    },
    /// A picture, or whatever else was attached.
    Attached {
        address: String,
        name: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_struck: bool,
    pub is_underlined: bool,
    pub is_code: bool,
    pub link: Option<Arc<Link>>,
    /// Which of the message's spoilers it's in: each is shown by itself.
    pub spoiler: Option<u16>,
}

#[derive(Debug, PartialEq)]
pub struct Link {
    /// Empty if it's no address that may be opened.
    pub address: String,
    pub title: Option<String>,
}

fn options() -> ParseOptions {
    ParseOptions {
        // GitHub's, without what isn't markdown in a message (`remarkDiscord.js`, DISABLED).
        constructs: Constructs {
            code_indented: false,
            thematic_break: false,
            heading_setext: false,
            definition: false,
            gfm_table: false,
            gfm_task_list_item: false,
            gfm_label_start_footnote: false,
            gfm_footnote_definition: false,
            ..Constructs::gfm()
        },
        ..ParseOptions::gfm()
    }
}

/// Quotes and lists in one another deeper than this are shown as they were typed: anybody can write a message that
/// would take the whole stack to go through.
const DEEPEST: usize = 40;

/// Slow enough (a tenth of a millisecond or so) to do once for each message.
pub fn read(text: &str) -> Vec<Block> {
    read_on(text, &mut 0)
}

/// One of a message's texts. `spoilers`: how many were in those before it, which is counted on.
pub fn read_on(text: &str, spoilers: &mut u16) -> Vec<Block> {
    let as_typed = || {
        let piece = Piece { what: What::Text(text.to_owned()), style: Style::default() };
        vec![Block::Paragraph(vec![piece])]
    };
    if text.trim().is_empty() {
        return Vec::new();
    }
    if is_deep(text) {
        return as_typed();
    }
    // Which isn't a character anybody types, and no font has.
    let text = &*text.replace('\0', "\u{fffd}");
    // The parser trusts itself: a mistake in it mustn't be how a message closes somebody's app.
    let seen = Seen::new(text);
    let parsed = catch_unwind(|| markdown::to_mdast(&seen.text, &options()));
    match parsed {
        Ok(Ok(root)) => tree::blocks(root, &seen, spoilers),
        _ => as_typed(),
    }
}

/// A message as the parser's given it. To JavaScript an emoji is two characters of no kind, to the parser it's
/// punctuation, beside which `**` may not start or end anything. So it gets others of no kind instead.
struct Seen {
    text: String,
    /// What each of them, from `FIRST` on, stands for.
    stand_for: Vec<char>,
}

impl Seen {
    /// The first of those that Unicode leaves to everybody.
    const FIRST: u32 = 0xe000;
    const COUNT: usize = 0x1900;

    fn new(text: &str) -> Self {
        let mut stand_for = Vec::new();
        let is_own = |c: char| ('\u{e000}'..'\u{f900}').contains(&c);
        if !text.contains(|c: char| c.len_utf16() == 2 || is_own(c)) {
            return Self { text: text.to_owned(), stand_for };
        }
        let mut stand_in = |c: char| {
            let at = stand_for.iter().position(|one| *one == c).unwrap_or(stand_for.len());
            // Nobody's message has as many different ones; if it did, the rest would be as the parser has them.
            if at == Self::COUNT {
                return c;
            }
            if at == stand_for.len() {
                stand_for.push(c);
            }
            u32::try_from(at).ok().and_then(|at| char::from_u32(Self::FIRST + at)).unwrap_or(c)
        };
        let is_two = |c: char| c.len_utf16() == 2;
        let text =
            text.chars().map(|c| if is_two(c) || is_own(c) { stand_in(c) } else { c }).collect();
        Self { text, stand_for }
    }

    /// A part of it, as it was written.
    fn written(&self, part: &str) -> String {
        if self.stand_for.is_empty() {
            return part.to_owned();
        }
        let written = |c: char| {
            let at = u32::from(c).checked_sub(Self::FIRST).and_then(|at| usize::try_from(at).ok());
            at.and_then(|at| self.stand_for.get(at)).copied().unwrap_or(c)
        };
        part.chars().map(written).collect()
    }

    /// What was written from here to there.
    fn between(&self, start: usize, end: usize) -> &str {
        self.text.get(start..end).unwrap_or_default()
    }
}

/// Whether something in it may be nested too deep: by its lines' beginnings, and by how many marks open at once.
fn is_deep(text: &str) -> bool {
    let mut opened = 0;
    text.lines().any(|line| {
        let marks = |c: &char| matches!(c, '>' | '-' | '+' | '*' | ' ' | '\t' | '.' | ')');
        let start = line.chars().take_while(|c| marks(c) || c.is_ascii_digit());
        let containers = start.filter(|c| matches!(c, '>' | '-' | '+' | '*' | '.' | ')')).count();
        opened += line.chars().filter(|c| *c == '[').count();
        containers > DEEPEST || opened > 25 * DEEPEST
    })
}
