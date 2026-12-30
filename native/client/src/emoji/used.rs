//! How often somebody uses each emoji, and their skin tone (`emoji/emojiUsage.js`, `emoji/quickReactions.js`). Which
//! emoji somebody uses says something of what they write in encrypted chats: the server keeps it for all their devices,
//! and can't read it.

use std::cmp::Reverse;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use reqwest::Method;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};

use super::all::{by_id, custom, find};
use crate::account::Session;
use crate::encryption::{EmojiUsage, OwnKeys, Refused};
use crate::server::{Failure, News, Server, network};

/// So that several used one after the other are saved at once.
const SAVES_AFTER: Duration = Duration::from_millis(if cfg!(test) { 5 } else { 2000 });
/// How often other devices may be faster.
const TRIES: usize = 5;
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

#[derive(Default)]
struct State {
    usage: EmojiUsage,
    /// What the server doesn't have yet, in order.
    unsaved: Vec<Use>,
    version: i64,
    /// What the account has is here: it can be added to.
    is_loaded: bool,
}

/// As the server has it.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    emoji_usage: Option<String>,
    version: i64,
}

enum Order {
    Save,
    SaveNow,
    Load,
    Take(Stored),
}

struct Inner {
    server: Server,
    keys: OwnKeys,
    state: Mutex<State>,
    changed: watch::Sender<()>,
}

/// Of whoever's logged in. Kept up to date for as long as there's a copy; copies are the same.
#[derive(Clone)]
pub struct Used {
    inner: Arc<Inner>,
    orders: mpsc::UnboundedSender<Order>,
}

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

impl Use {
    fn count(&self, usage: &mut EmojiUsage) {
        match self {
            Self::Anywhere(id) => add(&mut usage.counts, id),
            Self::Reaction(id) => add(&mut usage.reactions, id),
            Self::Tone(tone) => usage.tone = Some(*tone),
        }
    }
}

impl Used {
    /// Asks for what the account has.
    pub fn new(server: &Server, session: &Session) -> Result<Self, Refused> {
        let keys = OwnKeys::new(&session.keys.encryption()?, session.account.id)?;
        let (orders, given) = mpsc::unbounded_channel();
        let inner = Arc::new(Inner {
            server: server.clone(),
            keys,
            state: Mutex::default(),
            changed: watch::channel(()).0,
        });
        network().spawn(inner.clone().follows(given));
        let used = Self { inner, orders };
        used.tell(Order::Load);
        Ok(used)
    }

    fn tell(&self, order: Order) {
        // It's there for as long as this is.
        let _ = self.orders.send(order);
    }

    fn note(&self, uses: impl IntoIterator<Item = Use>) {
        let mut state = self.inner.state();
        for one in uses {
            one.count(&mut state.usage);
            state.unsaved.push(one);
        }
        drop(state);
        self.inner.changed.send_replace(());
        self.tell(Order::Save);
    }

    /// One was written. `id`: an emoji's, or [`Self::custom_id`].
    pub fn used(&self, id: &str) {
        self.note([Use::Anywhere(id.to_owned())]);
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
        self.note([Use::Reaction(id)].into_iter().chain(anywhere));
    }

    /// 0 is yellow, 1 to 5 light to dark.
    pub fn tone(&self) -> u8 {
        self.inner.state().usage.tone.unwrap_or(0)
    }

    pub fn set_tone(&self, tone: u8) {
        self.note((tone <= 5).then_some(Use::Tone(tone)));
    }

    /// The ids of those used most.
    pub fn most(&self, most: usize) -> Vec<String> {
        most_used(&self.inner.state().usage.counts).take(most).map(str::to_owned).collect()
    }

    /// Those somebody reacts with most. `name_of`: what a guild's emoji is called now, None if it can't be used.
    pub fn quick(&self, most: usize, name_of: impl Fn(&str) -> Option<String>) -> Vec<Quick> {
        let state = self.inner.state();
        let tone = state.usage.tone.unwrap_or(0);
        let own: Vec<_> = most_used(&state.usage.reactions).take(LOOKED_AT).collect();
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
    }

    /// Tells whenever it's another.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.inner.changed.subscribe()
    }

    /// What the server tells of.
    pub fn hear(&self, news: &News) {
        let News::Event { kind, body } = news else { return };
        match &**kind {
            // It's connected again: something may have been missed, or not saved.
            "presence_snapshot" => self.tell(Order::Load),
            "emoji_usage" => {
                if let Ok(stored) = Stored::deserialize(body) {
                    self.tell(Order::Take(stored));
                }
            }
            _ => {}
        }
    }

    /// The window's closed or out of sight: it doesn't wait for more.
    pub fn save_now(&self) {
        self.tell(Order::SaveNow);
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One thing after the other: this device's own save comes back only once it's known to be that.
    async fn follows(self: Arc<Self>, mut orders: mpsc::UnboundedReceiver<Order>) {
        let mut saves_at: Option<Instant> = None;
        loop {
            let waits = async {
                match saves_at {
                    Some(at) => sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            let order = tokio::select! {
                order = orders.recv() => order,
                () = waits => Some(Order::SaveNow),
            };
            match order {
                None => return,
                Some(Order::Save) => saves_at = Some(Instant::now() + SAVES_AFTER),
                Some(Order::SaveNow) => {
                    saves_at = None;
                    self.save().await;
                }
                Some(Order::Load) => {
                    // Without an answer it's asked for again once there's a connection.
                    if let Ok(stored) = self.server.get("emoji-usage").send::<Stored>().await {
                        self.take(&stored);
                        self.save().await;
                    }
                }
                Some(Order::Take(stored)) => self.take(&stored),
            }
        }
    }

    /// What another device saved, with what this one has to add.
    fn take(&self, stored: &Stored) {
        let is_old = |state: &State| state.is_loaded && stored.version <= state.version;
        if is_old(&self.state()) {
            return;
        }
        let usage = stored.emoji_usage.as_deref().map(|sealed| self.keys.open_emoji(sealed));
        // One that can't be read is never written over.
        let Ok(mut usage) = usage.transpose().map(Option::unwrap_or_default) else { return };
        let mut state = self.state();
        for one in &state.unsaved {
            one.count(&mut usage);
        }
        (state.usage, state.version, state.is_loaded) = (usage, stored.version, true);
        drop(state);
        self.changed.send_replace(());
    }

    async fn save(&self) {
        for _ in 0..TRIES {
            let (count, body) = {
                let state = self.state();
                if !state.is_loaded || state.unsaved.is_empty() {
                    return;
                }
                let sealed = self.keys.seal_emoji(&state.usage);
                (state.unsaved.len(), json!({ "emojiUsage": sealed, "version": state.version }))
            };
            #[derive(Deserialize)]
            struct Saved {
                version: i64,
            }
            let asked = self.server.ask(Method::PUT, "emoji-usage").with(&body);
            match asked.send::<Saved>().await {
                Ok(saved) => {
                    let mut state = self.state();
                    state.version = state.version.max(saved.version);
                    state.unsaved.drain(..count);
                    // What was used meanwhile has an order of its own.
                    return;
                }
                Err(Failure { status: Some(409), answer, .. }) => {
                    let Ok(stored) = Stored::deserialize(answer) else { return };
                    self.take(&stored);
                }
                // It's kept until the next one, or the next connection.
                Err(_) => return,
            }
        }
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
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
        until("loaded", || used.inner.state().is_loaded);
        for _ in 0..2 {
            used.reacted("👋🏽", false);
        }
        used.reacted("<:parrot:42>", true);
        used.reacted("nothing", false);
        used.used("joy");
        used.set_tone(2);
        used.set_tone(6);
        assert_eq!(texts(&used, 3), ["👋🏼", "<:parrot:42>", "👍🏼"]);
        let is_saved = || used.inner.state().unsaved.is_empty();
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
