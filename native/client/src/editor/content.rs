//! What a message box holds: text, with the things in it that aren't text (attachments, custom
//! emoji, mentions, times), and its conversion to and from message text, the markdown that's sent
//! and stored (client/src/editor/messageDoc.js).

use std::{ops::Range, sync::LazyLock};

use regex::{Captures, Regex};
use zeroize::Zeroize;

use crate::theme::Colour;

/// Stands in the text for each object.
pub const OBJECT: char = '\u{fffc}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Object {
    /// A draft's attachment, by its number in the draft.
    Attachment {
        id: u64,
        name: String,
    },
    /// An attachment of a sent message being edited: its markup stays exactly as it was, as its
    /// address carries the file's key.
    SentAttachment {
        name: String,
        markup: String,
    },
    CustomEmoji {
        id: String,
        name: String,
    },
    Person {
        id: String,
        name: String,
    },
    Role {
        id: String,
        name: String,
        colour: Option<Colour>,
    },
    Channel {
        id: String,
        name: String,
    },
    /// `unix` as it was written; `style` is one of `tTdDfFR`.
    Time {
        unix: String,
        style: Option<char>,
    },
}

impl Object {
    fn write(&self, into: &mut String) {
        match self {
            Self::Attachment { id, name } => {
                into.push_str("![");
                for c in name.chars() {
                    if "\\[]*_`~&".contains(c) {
                        into.push('\\');
                    }
                    into.push(c);
                }
                into.push_str(&format!("](attachment:{id})"));
            }
            Self::SentAttachment { markup, .. } => into.push_str(markup),
            Self::CustomEmoji { id, name } => into.push_str(&format!("<:{name}:{id}>")),
            Self::Person { id, .. } => into.push_str(&format!("<@{id}>")),
            Self::Role { id, .. } => into.push_str(&format!("<@&{id}>")),
            Self::Channel { id, .. } => into.push_str(&format!("<#{id}>")),
            Self::Time { unix, style: None } => into.push_str(&format!("<t:{unix}>")),
            Self::Time { unix, style: Some(style) } => {
                into.push_str(&format!("<t:{unix}:{style}>"));
            }
        }
    }
}

/// Who and what a message may mention here. Somebody unknown stays as the text `<@id>`.
pub trait Names {
    fn person(&self, id: &str) -> Option<String>;
    fn role(&self, id: &str) -> Option<(String, Option<Colour>)>;
    fn channel(&self, id: &str) -> Option<String>;
}

/// A chat where nothing can be mentioned.
pub struct NoNames;

impl Names for NoNames {
    fn person(&self, _: &str) -> Option<String> {
        None
    }
    fn role(&self, _: &str) -> Option<(String, Option<Colour>)> {
        None
    }
    fn channel(&self, _: &str) -> Option<String> {
        None
    }
}

/// Text with an `OBJECT` for each of `objects`, in order. Lines end with `\n`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    text: String,
    objects: Vec<Object>,
}

/// It may have been private: a password, or part of an encrypted chat.
impl Drop for Content {
    fn drop(&mut self) {
        self.text.zeroize();
    }
}

impl From<Object> for Content {
    fn from(object: Object) -> Self {
        Self { text: OBJECT.into(), objects: vec![object] }
    }
}

impl Content {
    /// Text and nothing else: what looks like a mention in it stays text.
    pub fn plain(text: &str) -> Self {
        let text = text.replace(OBJECT, "").replace("\r\n", "\n").replace('\r', "\n");
        Self { text, objects: Vec::new() }
    }

    /// From message text, with its objects.
    pub fn parse(message: &str, names: &dyn Names) -> Self {
        static OBJECTS: LazyLock<Regex> = LazyLock::new(|| {
            let pattern = concat!(
                r"!\[((?:\\.|[^\]\\\n])*)\]\((?:attachment:([0-9]+)|(https?://[^)\s]+))\)",
                r"|<:([A-Za-z0-9_]+):([A-Za-z0-9_]+)>|<@([0-9]+)>|<@&([0-9]+)>|<#([0-9]+)>",
                r"|<t:(-?[0-9]{1,13})(?::([tTdDfFR]))?>",
            );
            Regex::new(pattern).expect("a fixed pattern")
        });
        let plain = Self::plain(message);
        let plain = plain.text();
        let mut content = Self::default();
        let mut last = 0;
        for found in OBJECTS.captures_iter(plain) {
            let Some(whole) = found.get(0) else { continue };
            let Some(object) = object(&found, names) else {
                continue;
            };
            content.text.push_str(&plain[last..whole.start()]);
            content.text.push(OBJECT);
            content.objects.push(object);
            last = whole.end();
        }
        content.text.push_str(&plain[last..]);
        content
    }

    /// The message text.
    pub fn message(&self) -> String {
        let mut message = String::with_capacity(self.text.len());
        let mut objects = self.objects.iter();
        for part in self.text.split_inclusive(OBJECT) {
            match part.strip_suffix(OBJECT) {
                Some(before) => {
                    message.push_str(before);
                    if let Some(object) = objects.next() {
                        object.write(&mut message);
                    }
                }
                None => message.push_str(part),
            }
        }
        message
    }

    /// With room for `length` more bytes: text that has to move leaves a copy behind.
    pub fn with_room(length: usize) -> Self {
        Self { text: String::with_capacity(length), objects: Vec::new() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The objects in part of the text.
    pub fn objects(&self, range: Range<usize>) -> &[Object] {
        let before = |at: usize| self.text[..at].matches(OBJECT).count();
        let first = before(range.start);
        &self.objects[first..first + self.text[range].matches(OBJECT).count()]
    }

    /// Every object, with where it is in the text.
    pub fn placed_objects(&self) -> impl Iterator<Item = (usize, &Object)> {
        self.text.match_indices(OBJECT).map(|(at, _)| at).zip(&self.objects)
    }

    /// The times in it that are told by how far off they are.
    pub fn counting(&self) -> impl Iterator<Item = i64> {
        self.objects.iter().filter_map(|object| match object {
            Object::Time { unix, style: Some('R') } => unix.parse().ok(),
            _ => None,
        })
    }

    pub fn slice(&self, range: Range<usize>) -> Self {
        Self { text: self.text[range.clone()].to_owned(), objects: self.objects(range).to_vec() }
    }

    /// Puts `with` in place of `range`, and gives what was there.
    pub fn replace(&mut self, range: Range<usize>, with: &Self) -> Self {
        let removed = self.slice(range.clone());
        let first = self.text[..range.start].matches(OBJECT).count();
        self.objects.splice(first..first + removed.objects.len(), with.objects.iter().cloned());
        self.text.replace_range(range, &with.text);
        removed
    }

    pub fn push(&mut self, more: &Self) {
        self.text.push_str(&more.text);
        self.objects.extend_from_slice(&more.objects);
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// `None` leaves it as text.
fn object(found: &Captures, names: &dyn Names) -> Option<Object> {
    let part = |group| found.get(group).map(|part| part.as_str());
    let owned = |group| part(group).unwrap_or_default().to_owned();
    if let Some(id) = part(2) {
        return Some(Object::Attachment { id: id.parse().ok()?, name: unescaped(&owned(1)) });
    }
    if part(3).is_some() {
        return Some(Object::SentAttachment { name: unescaped(&owned(1)), markup: owned(0) });
    }
    if part(5).is_some() {
        return Some(Object::CustomEmoji { id: owned(5), name: owned(4) });
    }
    if let Some(id) = part(6) {
        return Some(Object::Person { name: names.person(id)?, id: owned(6) });
    }
    if let Some(id) = part(7) {
        let (name, colour) = names.role(id)?;
        return Some(Object::Role { id: owned(7), name, colour });
    }
    if let Some(id) = part(8) {
        return Some(Object::Channel { name: names.channel(id)?, id: owned(8) });
    }
    // The furthest a JavaScript date goes.
    const FURTHEST: u64 = 8_640_000_000_000;
    let seconds: i64 = part(9)?.parse().ok()?;
    (seconds.unsigned_abs() <= FURTHEST)
        .then(|| Object::Time { unix: owned(9), style: part(10).and_then(|s| s.chars().next()) })
}

fn unescaped(name: &str) -> String {
    let mut plain = String::with_capacity(name.len());
    let mut chars = name.chars();
    while let Some(c) = chars.next() {
        plain.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
    }
    plain
}
