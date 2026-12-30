//! What an error says and offers, whatever went wrong (`describeError` in `client/src/utils/errors.js`).

use crate::i18n::Language;
use crate::server::{Failure, Kind};
use crate::{account, chat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Broken,
    /// The server can't be reached: it's worth trying again by itself once it can.
    Unreachable,
    /// It can't be reached, and this chat isn't kept on this device.
    NotSaved,
    /// This device can't read messages: only logging in again helps.
    NoKeys,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub sort: Sort,
    pub text: String,
    /// The same may work a moment later.
    pub can_retry: bool,
    /// For a report of a bug, if it was the server's.
    pub detail: Option<String>,
}

impl Problem {
    /// One of this device's own, already in words.
    pub fn new(text: impl Into<String>) -> Self {
        Self { sort: Sort::Broken, text: text.into(), can_retry: false, detail: None }
    }

    pub fn not_saved(language: Language) -> Self {
        let text = language.text("app.offline.notSaved", &[]);
        Self { sort: Sort::NotSaved, ..Self::new(text) }
    }

    pub fn server(failure: &Failure, language: Language) -> Self {
        let is_offline = failure.kind == Kind::Offline;
        Self {
            sort: if is_offline { Sort::Unreachable } else { Sort::Broken },
            text: failure.text(language, None),
            can_retry: failure.can_retry(),
            detail: Some(failure.detail()),
        }
    }

    pub fn chat(trouble: &chat::Trouble, language: Language) -> Self {
        match trouble {
            chat::Trouble::Server(failure) => Self::server(failure, language),
            chat::Trouble::NoKeys => {
                Self { sort: Sort::NoKeys, ..Self::new(trouble.text(language)) }
            }
            _ => Self::new(trouble.text(language)),
        }
    }

    pub fn account(trouble: &account::Trouble, language: Language) -> Self {
        match trouble {
            account::Trouble::Server(failure) => Self::server(failure, language),
            _ => Self::new(trouble.text(language)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_went_wrong() {
        let english = Language::English;
        let mut failure = Failure::odd();
        failure.asked = "GET /config".into();
        let broken = Problem::chat(&chat::Trouble::Server(failure.clone()), english);
        assert_eq!((broken.sort, broken.can_retry), (Sort::Broken, true));
        assert_eq!(broken.detail.as_deref(), Some("unreadable · GET /config"));
        failure.kind = Kind::Offline;
        assert_eq!(Problem::server(&failure, english).sort, Sort::Unreachable);
        let ours = [
            chat::Trouble::NoKeys,
            chat::Trouble::KeyChanged("Ann".into()),
            chat::Trouble::CantSend(vec!["Ann".into()]),
            chat::Trouble::CantUseKey(Some("Ann".into())),
            chat::Trouble::CantUseKey(None),
            chat::Trouble::BadLog,
            chat::Trouble::OldLog,
            chat::Trouble::CantReadName,
            chat::Trouble::KeepsChanging,
            chat::Trouble::Refused,
            chat::Trouble::NotUploaded(None),
            chat::Trouble::NotUploaded(Some(403)),
        ];
        for trouble in ours {
            let problem = Problem::chat(&trouble, english);
            assert!(problem.text.contains(' ') && problem.detail.is_none(), "{problem:?}");
            assert_eq!(problem.sort == Sort::NoKeys, matches!(trouble, chat::Trouble::NoKeys));
        }
        assert!(Problem::not_saved(english).text.contains("saved"));
    }
}
