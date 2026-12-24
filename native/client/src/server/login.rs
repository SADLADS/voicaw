//! What shows the server who's asking. Whoever has it is logged in, so it's never in a log or an error.

use std::fmt;

use data_encoding::BASE64URL_NOPAD;
use reqwest::header::HeaderValue;
use serde::Deserialize;
use tokio_tungstenite::tungstenite::Message;
use zeroize::Zeroizing;

#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    token: Zeroizing<String>,
    pub user: i64,
    /// Which of the account's logins: it stays the same when the token's renewed.
    pub session: String,
}

/// What a token says of itself. Only the server can check it, and it does.
#[derive(Deserialize)]
struct Claims {
    id: i64,
    sid: String,
}

impl Login {
    /// None if it's no login.
    pub fn read(token: &str) -> Option<Self> {
        let claims = BASE64URL_NOPAD.decode(token.split('.').nth(1)?.as_bytes()).ok()?;
        let Claims { id, sid } = serde_json::from_slice(&claims).ok()?;
        HeaderValue::from_str(token).ok()?;
        Some(Self { token: Zeroizing::new(token.to_owned()), user: id, session: sid })
    }

    /// To keep, encrypted.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// What a websocket begins with.
    pub(super) fn introduction(&self) -> Message {
        serde_json::json!({ "type": "identify", "token": *self.token }).to_string().into()
    }

    pub(super) fn header(&self) -> HeaderValue {
        let bearer = Zeroizing::new(format!("Bearer {}", *self.token));
        let mut value = HeaderValue::from_str(&bearer).expect("looked at when it was read");
        value.set_sensitive(true);
        value
    }
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Login(of {})", self.user)
    }
}
