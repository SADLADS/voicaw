//! What somebody's told about a call that isn't there any more, or never was.

use crate::chat::{Trouble, Unusable};
use crate::i18n::Language;
use crate::server::Failure;

#[derive(Debug)]
pub struct Notice(Why);

#[derive(Debug)]
enum Why {
    /// What's said, and whose name's in it, if anybody's.
    Said(&'static str, String),
    Trouble {
        trouble: Trouble,
        /// If the server refused without saying why.
        instead: &'static str,
    },
}

impl Notice {
    pub(super) fn of(text: &'static str) -> Self {
        Self::about(text, "")
    }

    pub(super) fn about(text: &'static str, name: &str) -> Self {
        Self(Why::Said(text, name.to_owned()))
    }

    pub(super) fn trouble(trouble: Trouble, instead: &'static str) -> Self {
        match trouble {
            Trouble::KeyChanged(name) => Self::about("calls.errors.keyChanged", &name),
            trouble => Self(Why::Trouble { trouble, instead }),
        }
    }

    pub fn text(&self, language: Language) -> String {
        match &self.0 {
            Why::Said(text, name) => language.text(text, &[("name", name)]),
            Why::Trouble { trouble: Trouble::Server(failure), instead } => {
                failure.text(language, Some(&language.text(instead, &[])))
            }
            Why::Trouble { trouble, .. } => trouble.text(language),
        }
    }
}

impl From<Unusable> for Notice {
    fn from(why: Unusable) -> Self {
        Self::of(match why {
            Unusable::JoinedAfter => "calls.errors.joinedAfter",
            Unusable::Unverified => "calls.errors.unverified",
            Unusable::NotPrivate => "calls.errors.notPrivate",
        })
    }
}

/// Why something came to nothing: in words already, or still to be put into them.
pub(super) enum Stopped {
    Said(Notice),
    Trouble(Trouble),
}

impl Stopped {
    pub fn notice(self, instead: &'static str) -> Notice {
        match self {
            Self::Said(notice) => notice,
            Self::Trouble(trouble) => Notice::trouble(trouble, instead),
        }
    }
}

impl From<Trouble> for Stopped {
    fn from(trouble: Trouble) -> Self {
        Self::Trouble(trouble)
    }
}

impl From<Failure> for Stopped {
    fn from(failure: Failure) -> Self {
        Self::Trouble(failure.into())
    }
}

impl From<Unusable> for Stopped {
    fn from(why: Unusable) -> Self {
        Self::Said(why.into())
    }
}
