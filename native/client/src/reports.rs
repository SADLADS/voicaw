//! Telling whoever runs the server about somebody, or about a message (`services/reportService.js`).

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
    /// One of a direct message's. The server can't read it: `text` only if whoever reports it shares it.
    Direct {
        message: i64,
        text: Option<String>,
    },
}

pub async fn report(
    server: &Server,
    what: &Reported,
    category: &str,
    note: &str,
) -> Result<(), Failure> {
    let mut body = match what {
        Reported::Person(person) => json!({ "kind": "user", "userId": person }),
        Reported::Direct { message, text } => {
            let mut body = json!({ "kind": "message", "place": "dm", "messageId": message });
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
