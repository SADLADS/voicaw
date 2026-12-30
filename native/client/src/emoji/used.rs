//! How often somebody uses each emoji, and their skin tone (`emoji/emojiUsage.js`, `emoji/quickReactions.js`). Which
//! emoji somebody uses says something of what they write in encrypted chats: the server keeps it for all their devices,
//! and can't read it.

use std::cmp::Reverse;
use std::time::Duration;

use tokio::sync::watch;

use super::all::{by_id, custom, find};
use crate::account::Session;
use crate::encryption::{EmojiUsage, OwnKeys, Refused};
use crate::server::{News, Server};
use crate::synced::{Own, Synced};

/// Of those reacted with, in case some can't be offered: they're of a guild that was left.
const LOOKED_AT: usize = 32;
/// Until there are enough of somebody's own.
const FIRST: [&str; 6] = ["+1", "heart", "joy", "open_mouth", "cry", "pray"];

#[derive(Clone, Debug)]
enum Use {
    Anywhere(String),
    Reaction(String),
    Tone(u8),
}

/// One that's offered to react with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quick {
    /// As it's sent.
    pub text: String,
    pub name: String,
    /// What's written between colons.
    pub code: String,
}

/// Of whoever's logged in. Copies are the same.
#[derive(Clone)]
pub struct Used(Synced<Use>);

fn add(counts: &mut Vec<(String, i64)>, id: &str) {
    match counts.iter_mut().find(|(one, _)| one == id) {
        Some((_, uses)) => *uses += 1,
        None => counts.push((id.to_owned(), 1)),
    }
}

/// Of those used as often, the first stays first.
fn most_used(counts: &[(String, i64)]) -> impl Iterator<Item = &str> {
    let mut all: Vec<_> = counts.iter().collect();
    all.sort_by_key(|(_, uses)| Reverse(*uses));
    all.into_iter().map(|(id, _)| &**id)
}

impl Own for Use {
    type All = EmojiUsage;
    const PATH: &'static str = "emoji-usage";
    const FIELD: &'static str = "emojiUsage";
    const NEWS: &'static str = "emoji_usage";
    const SAVES_AFTER: Duration = Duration::from_millis(if cfg!(test) { 5 } else { 2000 });

    fn change(&self, usage: &mut EmojiUsage) {
        match self {
            Self::Anywhere(id) => add(&mut usage.counts, id),
            Self::Reaction(id) => add(&mut usage.reactions, id),
            Self::Tone(tone) => usage.tone = Some(*tone),
        }
    }

    fn open(keys: &OwnKeys, sealed: &str) -> Result<EmojiUsage, Refused> {
        keys.open_emoji(sealed)
    }

    fn seal(keys: &OwnKeys, usage: &EmojiUsage) -> Option<String> {
        Some(keys.seal_emoji(usage))
    }
}

impl Used {
    /// Asks for what the account has.
    pub fn new(server: &Server, session: &Session) -> Result<Self, Refused> {
        Synced::new(server, session).map(Self)
    }

    /// One was written. `id`: an emoji's, or [`Self::custom_id`].
    pub fn used(&self, id: &str) {
        self.0.change([Use::Anywhere(id.to_owned())]);
    }

    pub fn custom_id(id: &str) -> String {
        format!("custom:{id}")
    }

    /// Somebody reacted with it. `is_counted`: as one that's used, already.
    pub fn reacted(&self, reaction: &str, is_counted: bool) {
        let id = match custom(reaction) {
            Some((_, id)) => Self::custom_id(id),
            None => match find(reaction) {
                Some(emoji) => emoji.id.to_owned(),
                None => return,
            },
        };
        let anywhere = (!is_counted).then(|| Use::Anywhere(id.clone()));
        self.0.change([Use::Reaction(id)].into_iter().chain(anywhere));
    }

    /// 0 is yellow, 1 to 5 light to dark.
    pub fn tone(&self) -> u8 {
        self.0.read(|usage| usage.tone.unwrap_or(0))
    }

    pub fn set_tone(&self, tone: u8) {
        self.0.change((tone <= 5).then_some(Use::Tone(tone)));
    }

    /// The ids of those used most.
    pub fn most(&self, most: usize) -> Vec<String> {
        self.0.read(|usage| most_used(&usage.counts).take(most).map(str::to_owned).collect())
    }

    /// Those somebody reacts with most. `name_of`: what a guild's emoji is called now, None if it can't be used.
    pub fn quick(&self, most: usize, name_of: impl Fn(&str) -> Option<String>) -> Vec<Quick> {
        self.0.read(|usage| {
            let tone = usage.tone.unwrap_or(0);
            let own: Vec<_> = most_used(&usage.reactions).take(LOOKED_AT).collect();
            let others = FIRST.into_iter().filter(|id| !own.contains(id));
            let quick = |id: &str| match id.strip_prefix("custom:") {
                Some(id) => name_of(id).map(|name| Quick {
                    text: format!("<:{name}:{id}>"),
                    code: name.clone(),
                    name,
                }),
                None => by_id(id).map(|emoji| Quick {
                    text: emoji.in_tone(tone).to_owned(),
                    name: emoji.name.to_owned(),
                    code: emoji.id.to_owned(),
                }),
            };
            own.iter().copied().chain(others).filter_map(quick).take(most).collect()
        })
    }

    /// Tells whenever it's another.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.0.changes()
    }

    /// What the server tells of.
    pub fn hear(&self, news: &News) {
        self.0.hear(news);
    }

    /// The window's closed or out of sight: it doesn't wait for more.
    pub fn save_now(&self) {
        self.0.save_now();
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

    fn until(what: &str, is_so: impl Fn() -> bool) {
        for _ in 0..500 {
            if is_so() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("never {what}");
    }

    fn texts(used: &Used, most: usize) -> Vec<String> {
        let of = |id: &str| (id == "42").then(|| "parrot".to_owned());
        used.quick(most, of).into_iter().map(|one| one.text).collect()
    }

    #[test]
    fn follows_the_account_as_todays_app_does() {
        let throwaway = Throwaway::start();
        throwaway.register("ann", PASSWORD);
        let (server, session) = throwaway.log_in("ann", PASSWORD).unwrap();
        let mut today = throwaway.todays_app("ann", PASSWORD);

        let used = Used::new(&server, &session).unwrap();
        assert_eq!(texts(&used, 6), ["👍", "❤️", "😂", "😮", "😢", "🙏"]);
        until("loaded", || used.0.is_loaded());
        for _ in 0..2 {
            used.reacted("👋🏽", false);
        }
        used.reacted("<:parrot:42>", true);
        used.reacted("nothing", false);
        used.used("joy");
        used.set_tone(2);
        used.set_tone(6);
        assert_eq!(texts(&used, 3), ["👋🏼", "<:parrot:42>", "👍🏼"]);
        let is_saved = || used.0.is_saved();
        until("saved", is_saved);
        let expected = json!({ "counts": { "wave": 2, "joy": 1 }, "reactions": { "wave": 2, "custom:42": 1 }, "tone": 2 });
        assert_eq!(today.does(json!(["emoji"])), expected);

        // Another device was faster: its uses, and this one's on top.
        let (live, mut news) = Live::start(&server, Presence::default());
        let theirs = json!(["emoji", { "fire": 3, "tada": 3 }, 1, { "custom:9": 7, "fire": 5 }]);
        today.does(theirs);
        used.used("tada");
        until("saved", is_saved);
        assert_eq!(used.most(9), ["tada", "fire"]);
        // One of a guild that was left isn't offered.
        assert_eq!((used.tone(), texts(&used, 2)), (1, vec!["🔥".to_owned(), "👍🏻".to_owned()]));
        let expected = json!({ "counts": { "tada": 4, "fire": 3 }, "reactions": { "custom:9": 7, "fire": 5 }, "tone": 1 });
        assert_eq!(today.does(json!(["emoji"])), expected);

        // What another device saves is heard of.
        today.does(json!(["emoji", { "eyes": 1 }, 0, {}]));
        wait_for(async {
            while used.most(9) != ["eyes"] {
                let heard = tokio::time::timeout(Duration::from_millis(100), news.recv()).await;
                if let Ok(Some(news)) = heard {
                    used.hear(&news);
                }
            }
        });
        drop(live);
    }
}
