//! What somebody keeps for themselves and has on every device: how often they use each emoji, and the words they taught
//! the spellchecker. It's encrypted here, and the server keeps one envelope of each kind that it can't read
//! (`server/ownEnvelopes.js`). A save names the version it was made from: if another device was faster, that one's
//! taken, and what was changed here is changed again on top of it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use reqwest::Method;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};

use crate::account::Session;
use crate::encryption::{OwnKeys, Refused};
use crate::server::{Failure, News, Server, network};

/// How often other devices may be faster.
const TRIES: usize = 5;

/// One kind of it.
pub(crate) trait Own: Send + 'static {
    /// All of it.
    type All: Default + Send;
    /// Where the server has it.
    const PATH: &'static str;
    /// What it's called in the server's answers.
    const FIELD: &'static str;
    /// The news that another device saved it.
    const NEWS: &'static str;
    /// So that several changes one after the other are saved at once.
    const SAVES_AFTER: Duration;

    fn change(&self, all: &mut Self::All);
    fn open(keys: &OwnKeys, sealed: &str) -> Result<Self::All, Refused>;
    /// None if it's too much to be kept.
    fn seal(keys: &OwnKeys, all: &Self::All) -> Option<String>;
}

struct State<T: Own> {
    all: T::All,
    /// What the server doesn't have yet, in order.
    unsaved: Vec<T>,
    version: i64,
    /// What the account has is here: it can be added to.
    is_loaded: bool,
}

/// As the server has it.
struct Stored {
    sealed: Option<String>,
    version: i64,
}

impl Stored {
    fn read<T: Own>(from: &Value) -> Option<Self> {
        let sealed = match from.get(T::FIELD)? {
            Value::Null => None,
            sealed => Some(sealed.as_str()?.to_owned()),
        };
        Some(Self { sealed, version: from["version"].as_i64()? })
    }
}

enum Order {
    Save,
    SaveNow,
    Load,
    Take(Stored),
}

struct Inner<T: Own> {
    server: Server,
    keys: OwnKeys,
    state: Mutex<State<T>>,
    changed: watch::Sender<()>,
}

/// Of whoever's logged in. Kept up to date for as long as there's a copy; copies are the same.
pub(crate) struct Synced<T: Own> {
    inner: Arc<Inner<T>>,
    orders: mpsc::UnboundedSender<Order>,
}

impl<T: Own> Clone for Synced<T> {
    fn clone(&self) -> Self {
        Self { inner: self.inner.clone(), orders: self.orders.clone() }
    }
}

impl<T: Own> Synced<T> {
    /// Asks for what the account has.
    pub fn new(server: &Server, session: &Session) -> Result<Self, Refused> {
        let keys = OwnKeys::new(&session.keys.encryption()?, session.account.id)?;
        let (orders, given) = mpsc::unbounded_channel();
        let state =
            State { all: T::All::default(), unsaved: Vec::new(), version: 0, is_loaded: false };
        let inner = Arc::new(Inner {
            server: server.clone(),
            keys,
            state: Mutex::new(state),
            changed: watch::channel(()).0,
        });
        network().spawn(inner.clone().follows(given));
        let synced = Self { inner, orders };
        synced.tell(Order::Load);
        Ok(synced)
    }

    fn tell(&self, order: Order) {
        // It's there for as long as this is.
        let _ = self.orders.send(order);
    }

    pub fn read<R>(&self, read: impl FnOnce(&T::All) -> R) -> R {
        read(&self.inner.state().all)
    }

    /// They count at once, and are saved after.
    pub fn change(&self, changes: impl IntoIterator<Item = T>) {
        let mut state = self.inner.state();
        for one in changes {
            one.change(&mut state.all);
            state.unsaved.push(one);
        }
        drop(state);
        self.inner.changed.send_replace(());
        self.tell(Order::Save);
    }

    /// Tells whenever it's another.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.inner.changed.subscribe()
    }

    /// What the server tells of.
    pub fn hear(&self, news: &News) {
        let News::Event { kind, body } = news else { return };
        if kind == "presence_snapshot" {
            // It's connected again: something may have been missed, or not saved.
            self.tell(Order::Load);
        } else if kind == T::NEWS
            && let Some(stored) = Stored::read::<T>(body)
        {
            self.tell(Order::Take(stored));
        }
    }

    pub fn save_now(&self) {
        self.tell(Order::SaveNow);
    }

    #[cfg(all(test, target_os = "linux"))]
    pub fn is_loaded(&self) -> bool {
        self.inner.state().is_loaded
    }

    #[cfg(all(test, target_os = "linux"))]
    pub fn is_saved(&self) -> bool {
        self.inner.state().unsaved.is_empty()
    }
}

impl<T: Own> Inner<T> {
    fn state(&self) -> MutexGuard<'_, State<T>> {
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
                Some(Order::Save) => saves_at = Some(Instant::now() + T::SAVES_AFTER),
                Some(Order::SaveNow) => {
                    saves_at = None;
                    self.save().await;
                }
                Some(Order::Load) => {
                    // Without an answer it's asked for again once there's a connection.
                    let answer = self.server.get(T::PATH).send::<Value>().await;
                    if let Some(stored) = answer.ok().as_ref().and_then(Stored::read::<T>) {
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
        let is_old = |state: &State<T>| state.is_loaded && stored.version <= state.version;
        if is_old(&self.state()) {
            return;
        }
        let all = stored.sealed.as_deref().map(|sealed| T::open(&self.keys, sealed));
        // One that can't be read is never written over.
        let Ok(mut all) = all.transpose().map(Option::unwrap_or_default) else { return };
        let mut state = self.state();
        for one in &state.unsaved {
            one.change(&mut all);
        }
        (state.all, state.version, state.is_loaded) = (all, stored.version, true);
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
                let Some(sealed) = T::seal(&self.keys, &state.all) else { return };
                (state.unsaved.len(), json!({ T::FIELD: sealed, "version": state.version }))
            };
            match self.server.ask(Method::PUT, T::PATH).with(&body).send::<Value>().await {
                Ok(saved) => {
                    let mut state = self.state();
                    state.version = state.version.max(saved["version"].as_i64().unwrap_or(0));
                    state.unsaved.drain(..count);
                    // What was changed meanwhile has an order of its own.
                    return;
                }
                Err(Failure { status: Some(409), answer, .. }) => {
                    let Some(stored) = Stored::read::<T>(&answer) else { return };
                    self.take(&stored);
                }
                // It's kept until the next one, or the next connection.
                Err(_) => return,
            }
        }
    }
}
