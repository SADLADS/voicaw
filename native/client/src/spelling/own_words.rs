//! The words somebody taught the spellchecker (`spellcheck/personalDictionary.js`), on all their devices. They're right
//! whatever their case, and shown as they were added.

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::sync::watch;

use crate::account::Session;
use crate::encryption::{OwnKeys, Refused};
use crate::server::{News, Server};
use crate::synced::{Own, Synced};

enum Change {
    Add(String),
    Remove(String),
}

impl Own for Change {
    /// In small letters, and as each was added.
    type All = BTreeMap<String, String>;
    const PATH: &'static str = "dictionary";
    const FIELD: &'static str = "dictionary";
    const NEWS: &'static str = "dictionary";
    const SAVES_AFTER: Duration = Duration::ZERO;

    fn change(&self, all: &mut Self::All) {
        match self {
            Self::Add(word) => all.insert(word.to_lowercase(), word.clone()),
            Self::Remove(word) => all.remove(&word.to_lowercase()),
        };
    }

    fn open(keys: &OwnKeys, sealed: &str) -> Result<Self::All, Refused> {
        let words = keys.open_words(sealed)?;
        Ok(words.into_iter().map(|word| (word.to_lowercase(), word)).collect())
    }

    fn seal(keys: &OwnKeys, all: &Self::All) -> Option<String> {
        keys.seal_words(&all.values().cloned().collect::<Vec<_>>())
    }
}

/// Of whoever's logged in. Copies are the same.
#[derive(Clone)]
pub struct OwnWords(Synced<Change>);

impl OwnWords {
    /// Asks for those the account has.
    pub fn new(server: &Server, session: &Session) -> Result<Self, Refused> {
        Synced::new(server, session).map(Self)
    }

    pub fn has(&self, word: &str) -> bool {
        self.0.read(|all| all.contains_key(&word.to_lowercase()))
    }

    /// As they were added.
    pub fn all(&self) -> Vec<String> {
        self.0.read(|all| all.values().cloned().collect())
    }

    pub fn add(&self, word: &str) {
        let word = word.trim();
        if !word.is_empty() && !self.has(word) {
            self.0.change([Change::Add(word.to_owned())]);
        }
    }

    pub fn remove(&self, word: &str) {
        if self.has(word) {
            self.0.change([Change::Remove(word.to_owned())]);
        }
    }

    /// Tells whenever they're others.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.0.changes()
    }

    /// What the server tells of.
    pub fn hear(&self, news: &News) {
        self.0.hear(news);
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::server::{Live, Presence, wait_for};
    use crate::throwaway::Throwaway;

    const PASSWORD: &str = "correct horse";

    #[test]
    fn follow_the_account_as_in_todays_app() {
        let throwaway = Throwaway::start();
        throwaway.register("ann", PASSWORD);
        let (server, session) = throwaway.log_in("ann", PASSWORD).unwrap();
        let mut today = throwaway.todays_app("ann", PASSWORD);
        let (live, mut news) = Live::start(&server, Presence::default());

        // Before it's known what the account has.
        let words = OwnWords::new(&server, &session).unwrap();
        for word in [" Voicaw ", "voicaw", "", "wrold"] {
            words.add(word);
        }
        assert!(words.has("VOICAW") && !words.has("world"));
        let mut until = |what: &str, is_so: &dyn Fn() -> bool| {
            wait_for(async {
                for _ in 0..300 {
                    if is_so() {
                        return;
                    }
                    let heard = tokio::time::timeout(Duration::from_millis(50), news.recv()).await;
                    if let Ok(Some(news)) = heard {
                        words.hear(&news);
                    }
                }
                panic!("never {what}");
            });
        };
        until("saved", &|| words.0.is_loaded() && words.0.is_saved());
        assert_eq!(today.does(json!(["words"])), json!(["Voicaw", "wrold"]));

        // Another device's: heard of, and this one's changes go on top of them.
        today.does(json!(["words", ["naïve", "Wrold"]]));
        until("heard of", &|| words.has("naïve"));
        assert_eq!(words.all(), ["naïve", "Wrold"]);
        words.remove("wrold");
        words.add("teh");
        until("saved again", &|| words.0.is_saved());
        assert_eq!(today.does(json!(["words"])), json!(["naïve", "teh"]));
        drop(live);
    }
}
