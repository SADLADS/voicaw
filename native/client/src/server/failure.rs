//! What went wrong with a request, and how to say it (Errors in docs/client.md; `client/src/utils/errors.js`).

use serde_json::Value;

use crate::i18n::Language;

/// Whose problem it is, which decides the words and whether trying again can help.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// No answer, or only from something in front of the server.
    Offline,
    Timeout,
    /// It broke there.
    Server,
    /// The login isn't good any more.
    Session,
    Forbidden,
    Gone,
    /// Too many of them.
    Rate,
    /// Any other rule of the server's.
    Rejected,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub kind: Kind,
    /// None if there was no answer.
    pub status: Option<u16>,
    /// All of the server's answer.
    pub answer: Value,
    /// What was asked for, such as `GET /config`. Never what was sent with it.
    pub asked: String,
}

impl Failure {
    /// An answer that isn't what this version of the app can read.
    pub(crate) fn odd() -> Self {
        Self::of(Kind::Server)
    }

    pub(super) fn of(kind: Kind) -> Self {
        Self { kind, status: None, answer: Value::Null, asked: String::new() }
    }

    pub(super) fn unanswered(error: &reqwest::Error) -> Self {
        // A server that can't be reached in time is out of reach, not slow.
        let is_slow = error.is_timeout() && !error.is_connect();
        Self::of(if is_slow { Kind::Timeout } else { Kind::Offline })
    }

    pub(super) fn answered(status: u16, answer: Value) -> Self {
        let mut failure = Self { status: Some(status), answer, ..Self::of(Kind::Rejected) };
        failure.kind = match status {
            // Our server never sends anybody elsewhere.
            ..=399 | 502 | 504 => Kind::Offline,
            // One of ours says why, one of a proxy's doesn't.
            503 if failure.says().is_none() => Kind::Offline,
            500.. => Kind::Server,
            401 => Kind::Session,
            403 => Kind::Forbidden,
            404 => Kind::Gone,
            429 => Kind::Rate,
            _ => Kind::Rejected,
        };
        failure
    }

    /// For a report of a bug: how it was answered, and what.
    pub fn detail(&self) -> String {
        let how = match (self.status, self.kind) {
            (Some(status), _) => status.to_string(),
            (None, Kind::Offline) => "offline".into(),
            (None, Kind::Timeout) => "timeout".into(),
            (None, _) => "unreadable".into(),
        };
        if self.asked.is_empty() { how } else { format!("{how} · {}", self.asked) }
    }

    /// There's no server to be reached just now.
    pub fn is_unreachable(&self) -> bool {
        matches!(self.kind, Kind::Offline | Kind::Timeout)
    }

    /// The server's own words, which are written for people.
    fn says(&self) -> Option<&str> {
        self.answer["error"].as_str().filter(|text| !text.trim().is_empty())
    }

    /// Which refusal it is, where the app has to know.
    pub fn code(&self) -> Option<&str> {
        self.answer["code"].as_str()
    }

    /// Whether the same request may work a moment later.
    pub fn can_retry(&self) -> bool {
        matches!(self.kind, Kind::Offline | Kind::Timeout | Kind::Server | Kind::Rate)
    }

    /// Whether the server won't take this device's login any more, so it's to be forgotten with all that's kept.
    /// Not when something in front of the server answers: that's only out of reach.
    pub fn is_login_refused(&self) -> bool {
        match self.status {
            Some(401) => true,
            Some(403 | 404) => self.answer["error"].is_string(),
            _ => false,
        }
    }

    /// To show. `instead`: what's said if the server gives no reason.
    pub fn text(&self, language: Language, instead: Option<&str>) -> String {
        let ours = |name: &str| language.text(&format!("errors.text.{name}"), &[]);
        let says = self.says();
        match self.kind {
            Kind::Offline => ours("offline"),
            Kind::Timeout => ours("timeout"),
            Kind::Server => says
                .filter(|_| self.status == Some(503))
                .map_or_else(|| ours("server"), String::from),
            // Logging in has its reason; without a login it's a technical one.
            Kind::Session => says
                .filter(|says| !says.to_ascii_lowercase().contains("authorization header"))
                .map_or_else(|| ours("session"), String::from),
            Kind::Forbidden | Kind::Gone | Kind::Rate | Kind::Rejected => {
                says.or(instead).map(String::from).unwrap_or_else(|| {
                    ours(match self.kind {
                        Kind::Forbidden => "forbidden",
                        Kind::Gone => "gone",
                        Kind::Rate => "rate",
                        _ => "rejected",
                    })
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn says_whose_problem_it_is() {
        let ours = |status| Failure::answered(status, json!({ "error": "Because", "code": "x" }));
        let proxy = |status| Failure::answered(status, Value::Null);
        let text = |failure: Failure| failure.text(Language::English, None);
        assert_eq!((ours(503).kind, proxy(503).kind), (Kind::Server, Kind::Offline));
        assert_eq!((text(ours(503)), ours(503).can_retry()), ("Because".into(), true));
        assert_eq!(
            text(ours(500)),
            "Something went wrong on Voicaw's side. Try again in a moment."
        );
        assert_eq!(
            (text(ours(400)), ours(400).code(), ours(400).can_retry()),
            ("Because".into(), Some("x"), false)
        );
        assert_eq!(proxy(302).kind, Kind::Offline);
        assert_eq!(proxy(403).text(Language::English, Some("No")), "No");
        let gone =
            Failure::answered(401, json!({ "error": "Missing or invalid Authorization header" }));
        assert_eq!(text(gone), "You've been logged out. Log in again.");
        let refused = |failure: Failure| failure.is_login_refused();
        assert!(refused(proxy(401)) && refused(ours(403)) && refused(ours(404)));
        assert!(
            !refused(proxy(403))
                && !refused(proxy(404))
                && !refused(ours(409))
                && !refused(ours(500))
        );
    }
}
