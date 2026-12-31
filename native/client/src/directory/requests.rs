//! What's asked of the server about it, and changed there. Every answer is for [`Directory::take`], which other devices
//! hear as news.

use reqwest::Method;
use serde_json::{Value, json};

use super::{Kept, List};
use crate::chat::{self, Chats};
use crate::pages::Route;
use crate::server::{Failure, Server};

impl List {
    fn path(self) -> &'static str {
        match self {
            Self::Me => "profile",
            Self::People => "dms-list",
            Self::Unread => "dm-get-unread",
            Self::Groups => "group-dms",
            Self::Bots => "bot-dms",
            Self::Friends => "friends",
            Self::Blocks => "blocks",
            Self::Settings => "conversation-settings",
        }
    }

    /// Or what it said when it could last be reached. Nothing's kept of bots, whose chats aren't either.
    pub async fn ask(self, chats: &Chats) -> Result<(Value, Kept), chat::Trouble> {
        if self == Self::Bots {
            return Ok((chats.server().get(self.path()).send().await?, Kept(false)));
        }
        chats.list(self.path()).await
    }
}

/// What came of asking somebody to be friends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// It's theirs to answer.
    Requested,
    /// They had asked already.
    Accepted,
    /// They were already.
    Friends,
}

/// One, and all friends and requests there are now: [`List::Friends`].
fn asked(answer: Value) -> Result<(Asked, Value), Failure> {
    let asked = match answer["result"].as_str() {
        Some("requested") => Asked::Requested,
        Some("accepted") => Asked::Accepted,
        Some("friends") => Asked::Friends,
        _ => return Err(Failure::odd()),
    };
    Ok((asked, answer))
}

/// Or says yes to them.
pub async fn add_friend(server: &Server, person: i64) -> Result<(Asked, Value), Failure> {
    asked(server.ask(Method::PUT, format!("friends/{person}")).send().await?)
}

pub async fn add_friend_by_name(
    server: &Server,
    username: &str,
) -> Result<(Asked, Value), Failure> {
    asked(server.post("friends", &json!({ "username": username })).send().await?)
}

/// Or says no to them, or takes back that they were asked. Gives [`List::Friends`].
pub async fn remove_friend(server: &Server, person: i64) -> Result<Value, Failure> {
    server.ask(Method::DELETE, format!("friends/{person}")).send().await
}

/// Gives [`List::Blocks`].
pub async fn set_blocked(server: &Server, person: i64, is_blocked: bool) -> Result<Value, Failure> {
    let method = if is_blocked { Method::PUT } else { Method::DELETE };
    server.ask(method, format!("blocks/{person}")).send().await
}

/// The same for a webhook, whose messages have no person behind them.
pub async fn set_webhook_blocked(
    server: &Server,
    webhook: i64,
    is_blocked: bool,
) -> Result<Value, Failure> {
    let method = if is_blocked { Method::PUT } else { Method::DELETE };
    server.ask(method, format!("blocks/webhooks/{webhook}")).send().await
}

/// Gives their profile, for [`Directory::meet`](super::Directory::meet).
pub async fn set_own_status(
    server: &Server,
    words: Option<&str>,
    emoji: Option<&str>,
) -> Result<Value, Failure> {
    let body = json!({ "customStatus": words, "customStatusEmoji": emoji });
    server.ask(Method::PUT, "profile").with(&body).send().await
}

/// Starts a conversation with a bot, or finds it. Gives it as [`List::Bots`] has it, for [`Directory::talks_to`].
///
/// [`Directory::talks_to`]: super::Directory::talks_to
pub async fn message_bot(server: &Server, bot: i64) -> Result<Value, Failure> {
    server.post("bot-dms", &json!({ "bot_id": bot })).send().await
}

/// All of it, for the bot too.
pub async fn delete_conversation(server: &Server, with_bot: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("bot-dms/{with_bot}")).done().await
}

/// To one conversation, by whose it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Pin(bool),
    /// For so many seconds, or until it's taken back.
    Mute(Option<u32>),
    Unmute,
}

/// What the server calls a conversation: its kind, and which.
pub(super) fn called(route: &Route) -> Option<(&'static str, String)> {
    match route {
        Route::Direct(person) => Some(("dm", person.to_string())),
        Route::Group(id) => Some(("group", id.clone())),
        Route::Bot(id) => Some(("bot", id.to_string())),
        Route::Friends | Route::Notes | Route::Guild { .. } | Route::Settings => None,
    }
}

/// Gives what's for [`Directory::take_setting`](super::Directory::take_setting).
pub async fn change_setting(
    server: &Server,
    conversation: &Route,
    change: Change,
) -> Result<Value, Failure> {
    let Some((kind, target)) = called(conversation) else { return Err(Failure::odd()) };
    let body = match change {
        Change::Pin(is_pinned) => json!({ "pinned": is_pinned }),
        Change::Mute(seconds) => json!({ "mute": { "duration": seconds } }),
        Change::Unmute => json!({ "mute": false }),
    };
    server
        .ask(Method::PUT, format!("conversation-settings/{kind}/{target}"))
        .with(&body)
        .send()
        .await
}

/// All of it, without opening it.
pub async fn mark_read(server: &Server, conversation: &Route) -> Result<(), Failure> {
    match conversation {
        Route::Direct(person) => {
            server.post(format!("dm-mark-read/{person}"), &json!({})).done().await
        }
        Route::Group(id) => {
            server.post(format!("group-dms/{id}/read"), &json!({ "latest": true })).done().await
        }
        Route::Bot(id) => server.post(format!("bot-dms/{id}/read"), &json!({})).done().await,
        Route::Friends | Route::Notes | Route::Guild { .. } | Route::Settings => Ok(()),
    }
}
