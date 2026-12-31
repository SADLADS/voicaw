//! Encrypted chats: direct messages, notes and groups, read and written as today's app does
//! (docs/auth-and-encryption.md, docs/group-dms.md). The server's never believed about whose keys are whose, who's
//! in a group, or who wrote what.

mod brief;
mod call;
mod calling;
mod changes;
mod contacts;
mod conversation;
mod events;
mod files;
mod group;
mod in_guild;
mod kept;
mod links;
mod message;
mod plain;
mod poll;
mod polling;
mod reactions;
mod reader;
mod rows;
mod timeline;
mod unsent;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use data_encoding::BASE64URL_NOPAD;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::watch;

pub use brief::{Forward, Onward, brief, copied, is_voice, shortened, thread_name, without_files};
pub use call::{CallLog, Called};
pub use calling::CallKey;
pub(crate) use calling::{Sealed, Unusable};
pub use changes::{Members, changes, with_changes, with_private};
pub use contacts::{Contacts, Trust};
pub use conversation::{Chat, PAGE, Page, Version};
pub use files::{Attached, Looking, attached_in, length_with};
pub use group::{GroupRow, Opened as Group, Problem};
pub use in_guild::{EMBED, InGuild, has_in_guild};
pub use kept::{Following, Found, HAS, Hits, Offline, Search, Wanted};
pub use links::{Preview, channel_link, file_name, site, youtube_video};
pub use message::{Body, Id, Message, Parent, Pin, Reaction};
pub use plain::{Byline, Calls, Field, File, Panel, Picture, Plain, Update, Used, Webhook};
pub use poll::{Added, Choice, LONGEST_OPTION, LONGEST_QUESTION, MOST_OPTIONS, Poll, Tally};
pub use polling::{Answer, DURATIONS, Votes, new_id};
pub use reactions::{Reacted, reacted};
pub use rows::{Above, Display, Row, Step, rows, steps};
pub use timeline::{Change, Timeline};
pub use unsent::{Outgoing, Unsent};

use crate::account::Session;
use crate::commands;
use crate::device::{self, Device};
use crate::directory::Kept;
use crate::encryption::{EncryptionKey, IdentityKey, PublicKeys, Refused, random};
use crate::i18n::Language;
use crate::page::Pages;
use crate::server::{Failure, Server};

#[derive(Debug)]
pub enum Trouble {
    Server(Failure),
    Device(device::Trouble),
    /// This device's own keys don't work: only logging in again helps.
    NoKeys,
    /// Somebody's key isn't the one it was. It's in their own chat that it can be looked at and accepted.
    KeyChanged(String),
    /// Their keys aren't right: nothing's sent until they are.
    CantSend(Vec<String>),
    CantUseKey(Option<String>),
    /// The list of who's in the group was tampered with.
    BadLog,
    /// It's an older list than one that was here already, or another.
    OldLog,
    CantReadName,
    KeepsChanging,
    /// The message or the emoji can't be encrypted, as it's no such thing.
    Refused,
    /// Where files are kept didn't take one: how it answered, if it did.
    NotUploaded(Option<u16>),
}

pub type Result<T, E = Trouble> = std::result::Result<T, E>;

impl From<Failure> for Trouble {
    fn from(failure: Failure) -> Self {
        Self::Server(failure)
    }
}

impl From<device::Trouble> for Trouble {
    fn from(trouble: device::Trouble) -> Self {
        Self::Device(trouble)
    }
}

impl From<Refused> for Trouble {
    fn from(Refused: Refused) -> Self {
        Self::Refused
    }
}

impl Trouble {
    /// Somebody else changed it at the same time.
    fn is_conflict(&self) -> bool {
        matches!(self, Self::Server(failure) if failure.status == Some(409))
    }

    pub fn text(&self, language: Language) -> String {
        let (key, name) = match self {
            Self::Server(failure) => return failure.text(language, None),
            Self::CantSend(names) => {
                return language.text("groups.errors.cantSend", &[("names", &names.join(", "))]);
            }
            Self::KeyChanged(name) => ("groups.errors.keyChanged", name.as_str()),
            Self::CantUseKey(Some(name)) => ("groups.errors.cantUseKey", name.as_str()),
            Self::CantUseKey(None) => ("groups.errors.cantUseSomeonesKey", ""),
            Self::NotUploaded(Some(status)) => {
                let status = status.to_string();
                return language.text("media.upload.failedStatus", &[("status", &status)]);
            }
            Self::NotUploaded(None) => ("media.upload.failed", ""),
            Self::NoKeys => ("chat.noKeys", ""),
            Self::OldLog => ("groups.errors.logRolledBack", ""),
            Self::CantReadName => ("groups.errors.cantReadName", ""),
            Self::KeepsChanging => ("groups.errors.keepsChanging", ""),
            Self::Device(_) | Self::BadLog | Self::Refused => ("errors.text.unknown", ""),
        };
        language.text(key, &[("name", &name)])
    }
}

/// Somebody, as the server tells of them. Their keys are only used through [`Contacts`].
#[derive(Clone, Debug, Deserialize)]
pub struct Person {
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
    identity_key: Option<String>,
    encryption_key: Option<String>,
    encryption_key_signature: Option<String>,
    /// Their account's gone: what they wrote can be read, but not answered.
    #[serde(default)]
    pub deleted_at: Option<i64>,
    /// When there was last a message between us.
    #[serde(default)]
    pub last_timestamp: Option<i64>,
}

impl Person {
    pub fn name(&self) -> &str {
        self.display_name.as_deref().filter(|name| !name.is_empty()).unwrap_or(&self.username)
    }

    /// The server says their keys are the same as `other`'s.
    pub fn has_keys_of(&self, other: &Self) -> bool {
        let keys = |it: &Self| {
            let signature = it.encryption_key_signature.clone();
            (it.identity_key.clone(), it.encryption_key.clone(), signature)
        };
        keys(self) == keys(other)
    }

    fn keys(&self) -> Option<PublicKeys> {
        Some(PublicKeys {
            identity: self.identity_key.clone()?,
            encryption: self.encryption_key.clone()?,
            signature: self.encryption_key_signature.clone()?,
        })
    }
}

/// Whoever's logged in, with their keys ready.
struct Me {
    id: i64,
    username: String,
    identity: IdentityKey,
    encryption: EncryptionKey,
    public: PublicKeys,
}

/// All chats of whoever's logged in. Copies are the same.
#[derive(Clone)]
pub struct Chats(Arc<Inner>);

/// The group, and what the server says of its call.
type TellsCall = Box<dyn Fn(&str, Value) + Send + Sync>;

struct Inner {
    server: Server,
    me: Me,
    contacts: Contacts,
    memory: group::Memory,
    offline: Arc<Offline>,
    search: Arc<Search>,
    /// Those that were opened, as they last were.
    groups: Mutex<HashMap<String, Arc<Group>>>,
    unsent: Unsent,
    pages: Pages,
    /// What's typed in each chat and wasn't sent yet: only in memory, too (`services/draftStore.js`).
    typed: Mutex<HashMap<String, String>>,
    /// The files attached to that.
    files: Mutex<HashMap<String, Vec<Attached>>>,
    going: files::Going,
    commands: commands::Kept,
    /// Told which call goes on in a group, or that there's none, whenever a group's fetched.
    calls: OnceLock<TellsCall>,
    /// What waits in each chat to be sent on there (`services/forwardStore.js`), and whoever shows it.
    onward: Mutex<HashMap<String, Onward>>,
    onward_changed: watch::Sender<()>,
}

impl Chats {
    /// Reads what's kept of them on this device: not for the window's thread. `offline`, `search`: whether those copies
    /// are kept (Settings -> Privacy).
    pub fn new(
        server: &Server,
        session: &Session,
        device: &Arc<Device>,
        (offline, search): (bool, bool),
    ) -> Result<Self> {
        let place = server.place();
        let keys = |Refused| Trouble::NoKeys;
        let me = Me {
            id: session.account.id,
            username: session.account.username.clone(),
            identity: session.keys.identity().map_err(keys)?,
            encryption: session.keys.encryption().map_err(keys)?,
            public: session.keys.public().map_err(keys)?,
        };
        Ok(Self(Arc::new(Inner {
            offline: Arc::new(Offline::new(device, place, me.id, offline)),
            search: Arc::new(Search::new(device, place, me.id, search)),
            server: server.clone(),
            contacts: Contacts::open(device, place, me.id)?,
            memory: group::Memory::open(device, place, me.id)?,
            me,
            groups: Mutex::default(),
            unsent: Unsent::default(),
            pages: Pages::default(),
            typed: Mutex::default(),
            files: Mutex::default(),
            going: files::Going::default(),
            commands: commands::Kept::default(),
            calls: OnceLock::new(),
            onward: Mutex::default(),
            onward_changed: watch::channel(()).0,
        })))
    }

    /// Only the first who asks is told.
    pub(crate) fn tell_calls(&self, tell: impl Fn(&str, Value) + Send + Sync + 'static) {
        let _ = self.0.calls.set(Box::new(tell));
    }

    /// It waits in that chat (`Chat::id`) to be sent, in place of what did before.
    pub fn set_onward(&self, chat: &str, what: Option<Onward>) {
        let mut onward = self.0.onward.lock().unwrap_or_else(PoisonError::into_inner);
        match what {
            Some(what) => onward.insert(chat.to_owned(), what),
            None => onward.remove(chat),
        };
        drop(onward);
        self.0.onward_changed.send_replace(());
    }

    pub(crate) fn server(&self) -> &Server {
        &self.0.server
    }

    /// Whoever's logged in: their id, and what they're called there.
    pub(crate) fn me(&self) -> (i64, &str) {
        (self.0.me.id, &self.0.me.username)
    }

    pub fn contacts(&self) -> &Contacts {
        &self.0.contacts
    }

    /// What we and somebody compare, to know that nobody's given us keys of their own. It takes a while.
    pub async fn safety_number(&self, person: i64) -> Result<String> {
        let number = self.heavy(move |inner| {
            // Our own key's the one in our backup, not the one the server says is ours.
            let mine = (inner.me.id, inner.me.public.identity.as_str());
            inner.contacts.safety_number(mine, person)
        });
        number.await
    }

    /// They've compared it, or take that back.
    pub async fn set_verified(&self, person: i64, is_verified: bool) -> Result<()> {
        self.heavy(move |inner| inner.contacts.set_verified(person, is_verified)).await
    }

    pub fn offline(&self) -> &Arc<Offline> {
        &self.0.offline
    }

    pub fn search(&self) -> &Arc<Search> {
        &self.0.search
    }

    /// Something the server says, or said when it could last be reached.
    pub(super) async fn listed<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let (answer, _) = self.list(path).await?;
        T::deserialize(answer).map_err(|_| Failure::odd().into())
    }

    pub(crate) async fn list(&self, path: &str) -> Result<(Value, Kept)> {
        let answer = self.0.server.get(path).send::<Value>().await;
        let path = path.to_owned();
        let listed = self.heavy(move |inner| match answer {
            Ok(answer) => {
                // Without room on the disk there's no copy, but the app works on.
                if let Ok(json) = serde_json::to_vec(&answer) {
                    let _ = inner.offline.keep_list(&path, &json);
                }
                Ok((answer, Kept(false)))
            }
            Err(failure) if failure.is_unreachable() => {
                let kept = inner.offline.list(&path).ok().flatten();
                kept.map(|kept| (kept, Kept(true))).ok_or(Trouble::Server(failure))
            }
            Err(failure) => Err(failure.into()),
        });
        listed.await
    }

    /// Everybody there is, the latest conversation first.
    pub async fn people(&self) -> Result<Vec<Person>> {
        self.listed("dms-list").await
    }

    pub async fn groups(&self) -> Result<Vec<GroupRow>> {
        self.listed("group-dms").await
    }

    /// Somebody's logged out: nothing of their chats stays but whose keys are whose, which warns them later. Waits for
    /// the disk.
    pub fn forget(&self) -> Result<()> {
        // Each on its own: one that fails leaves none of the others behind.
        let groups = self.0.memory.forget_all();
        let offline = self.0.offline.set_on(false).map_err(device::Trouble::from);
        let search = self.0.search.set_on(false).map_err(device::Trouble::from);
        groups?;
        offline?;
        Ok(search?)
    }

    fn keep_open(&self, group: Group) -> Arc<Group> {
        let group = Arc::new(group);
        let mut groups = self.0.groups.lock().unwrap_or_else(PoisonError::into_inner);
        groups.insert(group.id.clone(), group.clone());
        group
    }

    async fn heavy<T: Send + 'static>(&self, work: impl FnOnce(&Inner) -> T + Send + 'static) -> T {
        let inner = self.0.clone();
        crate::server::heavy(move || work(&inner)).await
    }
}

/// What the server knows one message by, however often it's sent.
fn nonce() -> String {
    BASE64URL_NOPAD.encode(&random::<16>())
}

/// In seconds, as all times of messages.
fn now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.unwrap_or_default().as_secs() as i64
}

fn read<T: serde::de::DeserializeOwned>(value: &Value) -> Option<T> {
    T::deserialize(value).ok()
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests;
