//! Telling whoever runs the server about somebody, or about a message (`services/reportService.js`).

use std::sync::Arc;

use serde_json::json;

use crate::server::{Failure, Server};

/// What's wrong: as the server knows it, and what it's called.
pub const CATEGORIES: [(&str, &str); 9] = [
    ("spam", "chat.report.categories.spam"),
    ("harassment", "chat.report.categories.harassment"),
    ("hate", "chat.report.categories.hate"),
    ("sexual", "chat.report.categories.sexual"),
    ("child_safety", "chat.report.categories.child_safety"),
    ("violence", "chat.report.categories.violence"),
    ("self_harm", "chat.report.categories.self_harm"),
    ("illegal", "chat.report.categories.illegal"),
    ("other", "chat.report.categories.other"),
];

/// The longest note, in UTF-16 units.
pub const LONGEST_NOTE: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reported {
    Person(i64),
    /// A direct one, or in `group`. The server can't read it: `text` only if whoever reports it shares it.
    Message {
        group: Option<Arc<str>>,
        message: i64,
        text: Option<String>,
    },
    /// In a guild, where the server can read it itself.
    InGuild(i64),
}

pub async fn report(
    server: &Server,
    what: &Reported,
    category: &str,
    note: &str,
) -> Result<(), Failure> {
    let mut body = match what {
        Reported::Person(person) => json!({ "kind": "user", "userId": person }),
        Reported::InGuild(message) => {
            json!({ "kind": "message", "place": "guild", "messageId": message })
        }
        Reported::Message { group, message, text } => {
            let place = if group.is_some() { "group" } else { "dm" };
            let mut body = json!({ "kind": "message", "place": place, "messageId": message });
            if let Some(group) = group {
                body["groupId"] = json!(group);
            }
            if let Some(text) = text {
                body["sharedText"] = json!(text);
            }
            body
        }
    };
    body["category"] = json!(category);
    if !note.trim().is_empty() {
        body["note"] = json!(note.trim());
    }
    server.post("reports", &body).done().await
}
