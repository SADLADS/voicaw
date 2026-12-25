//! The line in front of a message's text, inside the encryption: what the sender says about it. Checked against
//! what the server says, so it can't deliver a message again as a new one, or as an answer or an edit it isn't.

use std::collections::{HashMap, HashSet};

use data_encoding::BASE64URL_NOPAD;

use super::json::{Fields, or_null, parse};
use super::{Refused, Result, random};

/// Clocks are off, and messages take a while.
const TOLERANCE: i64 = 15 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    /// The sender's own, random.
    pub id: String,
    /// In seconds, as are all times here.
    pub at: i64,
    pub links: Links,
}

/// Which messages it's about, by the server's ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Links {
    pub reply_to: Option<i64>,
    /// The message this is a new text of.
    pub edit_of: Option<i64>,
}

/// What the server says of a message.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub id: i64,
    pub reply_to: Option<i64>,
    pub edited: bool,
    /// When it was sent, or edited if it was. None if it isn't known.
    pub at: Option<i64>,
}

impl Sent {
    pub(super) fn new(links: Links, now: i64) -> Self {
        Self { id: BASE64URL_NOPAD.encode(&random::<12>()), at: now, links }
    }

    /// In front of the text.
    pub(super) fn with(&self, text: &str) -> String {
        let Links { reply_to, edit_of } = self.links;
        let (reply, edit) = (or_null(reply_to), or_null(edit_of));
        format!(r#"{{"id":"{}","at":{},"r":{reply},"e":{edit}}}{}{text}"#, self.id, self.at, '\n')
    }

    /// The text, and what's said about it.
    pub(super) fn split(mut message: String) -> Result<(String, Self)> {
        let end = message.find('\n').ok_or(Refused)?;
        let header = parse(&message[..end]).ok_or(Refused)?;
        let id = header.text("id")?;
        let is_ours = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        if id.len() != 16 || !id.bytes().all(is_ours) {
            return Err(Refused);
        }
        let links =
            Links { reply_to: header.whole_or_null("r")?, edit_of: header.whole_or_null("e")? };
        let sent = Self { id: id.to_owned(), at: header.whole("at")?, links };
        message.drain(..=end);
        Ok((message, sent))
    }

    /// Whether it's the message the server says it is. If not, it's shown with a warning.
    pub fn fits(&self, row: &Row) -> bool {
        self.links == Links { reply_to: row.reply_to, edit_of: row.edited.then_some(row.id) }
            && row.at.is_none_or(|at| at.abs_diff(self.at) <= TOLERANCE as u64)
    }
}

/// Which messages of a chat are copies the server made of another. `sent`: their ids, and their senders' own ones, the
/// oldest first; the first of each stays.
pub fn copies<'a>(sent: impl IntoIterator<Item = (i64, &'a str)>) -> HashSet<i64> {
    let mut first = HashMap::new();
    let is_copy = |(id, sent): &(i64, &'a str)| *first.entry(*sent).or_insert(*id) != *id;
    sent.into_iter().filter(is_copy).map(|(id, _)| id).collect()
}
