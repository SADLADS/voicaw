//! Groups: who's in them by their signed log, the keys of their periods, their names, and changing any of it
//! (`client/src/services/groupKeys.js`).
//!
//! A new key only ever goes to those the checked log names, each by the encryption key that their identity in the
//! log signed: the server can't slip anybody in.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use data_encoding::BASE64;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use zeroize::Zeroizing;

use super::{Chats, Inner, Person, Result, Trouble, Trust, now};
use crate::device::Device;
use crate::encryption::{
    self, Change, EpochKey, KeyCopy, Log, LogEntry, Name, NewName, Picture, PublicKeys, Record,
    SignedName, new_record, verify_encryption_key,
};
use crate::server::Place;

const PURPOSE: &str = "voicaw/device-groups/v1";
/// Somebody else may change the group just then.
const ATTEMPTS: usize = 3;

/// A group in the list of conversations.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GroupRow {
    pub id: String,
    pub owner_id: Option<i64>,
    pub members: Vec<GroupMember>,
    pub last_timestamp: Option<i64>,
    pub unread: u64,
    pub last_unread_sender_id: Option<i64>,
    pub last_unread_timestamp: Option<i64>,
    name_ciphertext: Option<String>,
    name_epoch: Option<i64>,
    name_version: Option<i64>,
    picture_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GroupMember {
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
}

impl GroupRow {
    /// None for one without an encrypted name.
    pub(crate) fn version(&self) -> i64 {
        self.name_version.unwrap_or(0)
    }
}

#[derive(Deserialize)]
pub(super) struct Detail {
    #[serde(flatten)]
    row: GroupRow,
    log: Vec<LogRow>,
    users: Vec<Person>,
    epochs: Vec<EpochRow>,
    latest_epoch: Option<Latest>,
    /// The one that goes on in it.
    #[serde(default)]
    call: Value,
}

#[derive(Deserialize)]
struct LogRow {
    seq: i64,
    record: String,
    signature: String,
}

#[derive(Deserialize)]
struct EpochRow {
    epoch: i64,
    log_seq: i64,
    creator_id: i64,
    envelope: String,
}

#[derive(Deserialize)]
struct Latest {
    epoch: i64,
}

#[derive(Clone)]
struct Epoch {
    key: EpochKey,
    /// After which entry of the log it was made, and by whom: bound into the key, not just said by the server.
    log_seq: i64,
    by: i64,
}

#[derive(Clone)]
struct KnownName {
    name: Name,
    /// Not if it's from somebody who's left, and wasn't here before: they could've signed it since. It isn't shown,
    /// only passed on.
    is_trusted: bool,
}

/// Somebody whose key keeps us from sending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub person: i64,
    pub name: String,
    /// Their key's another than before, which can be accepted. Otherwise it isn't the one in the log: they have to
    /// be taken out and added again.
    pub can_accept: bool,
}

/// A group, checked, as it was when it was opened.
#[derive(Clone)]
pub struct Opened {
    pub id: String,
    pub row: GroupRow,
    /// Everybody who's ever been in it.
    pub people: Vec<Person>,
    pub problems: Vec<Problem>,
    pub(super) log: Log,
    epochs: BTreeMap<i64, Epoch>,
    name: Option<KnownName>,
    latest_epoch: i64,
}

impl Opened {
    pub fn members(&self) -> impl Iterator<Item = i64> {
        self.log.members.iter().map(|(id, _)| *id)
    }

    pub fn owner(&self) -> Option<i64> {
        self.log.owner
    }

    /// Who's come and gone, for the list of messages.
    pub fn changes(&self) -> &[Record] {
        &self.log.records
    }

    /// Empty without one. None if it can't be read.
    pub fn name(&self) -> Option<&str> {
        match &self.name {
            Some(known) if known.is_trusted => Some(&known.name.name),
            Some(_) => Some(""),
            None => (self.row.version() == 0).then_some(""),
        }
    }

    pub fn picture(&self) -> Option<&Picture> {
        self.name.as_ref().filter(|known| known.is_trusted)?.name.picture.as_ref()
    }

    pub(super) fn key(&self, epoch: i64) -> Option<&EpochKey> {
        self.epochs.get(&epoch).map(|epoch| &epoch.key)
    }

    /// Whether everybody who has this key is still in the group: a call goes on with its key while people come, but
    /// not once somebody's left.
    pub fn is_still_private(&self, epoch: i64) -> bool {
        let holders = self
            .epochs
            .get(&epoch)
            .and_then(|epoch| self.log.members_at.get(epoch.log_seq as usize));
        holders.is_some_and(|holders| holders.iter().all(|who| self.log.has(*who)))
    }

    /// The key made for the group as it is now, by somebody in it. Never by which one the server says is the latest.
    pub(super) fn epoch_now(&self) -> Option<i64> {
        let last = self.log.records.len() as i64 - 1;
        let is_now = |epoch: &Epoch| epoch.log_seq == last && self.log.has(epoch.by);
        self.epochs.iter().rev().find(|(_, epoch)| is_now(epoch)).map(|(number, _)| *number)
    }

    fn person(&self, id: i64) -> Option<&Person> {
        self.people.iter().find(|person| person.id == id)
    }

    /// Somebody's encryption key, if their identity in the log signed it.
    fn encryption_key_of(&self, who: i64) -> Result<&str> {
        let person = self.person(who);
        let signed = || {
            let identity = self.log.identity_of(who)?.to_owned();
            let keys = PublicKeys { identity, ..person?.keys()? };
            verify_encryption_key(&keys).then(|| person?.encryption_key.as_deref())?
        };
        signed().ok_or_else(|| Trouble::CantUseKey(person.map(|person| person.name().to_owned())))
    }

    /// Every new key comes with the group's name, encrypted again. None for a group that has no encrypted one.
    fn name_to_carry(&self) -> Result<Option<(&SignedName, i64)>> {
        match (self.row.version(), &self.name) {
            (0, _) => Ok(None),
            (version, Some(known)) => Ok(Some((&known.name.signed, version))),
            (_, None) => Err(Trouble::CantReadName),
        }
    }

    fn refuse_if_problems(&self) -> Result<()> {
        if self.problems.is_empty() {
            return Ok(());
        }
        Err(Trouble::CantSend(self.problems.iter().map(|problem| problem.name.clone()).collect()))
    }
}

/// What was seen of the groups before, so that the server can't go back to it, or to another story.
pub(super) struct Memory {
    device: Arc<Device>,
    file: String,
    known: Mutex<BTreeMap<String, Known>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
struct Known {
    /// How long the log was, and the hash of its last entry.
    length: usize,
    hash: String,
    /// The newest name's signed record, as base64.
    name: Option<String>,
}

impl Memory {
    pub fn open(device: &Arc<Device>, place: &Place, me: i64) -> Result<Self> {
        let file = device.file_of("groups", place, me);
        let known = Mutex::new(device.kept(&file, PURPOSE)?.unwrap_or_default());
        Ok(Self { device: device.clone(), file, known })
    }

    fn of(&self, group: &str) -> Option<Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner).get(group).cloned()
    }

    fn name_of(&self, group: &str) -> Option<Name> {
        let signed = BASE64.decode(self.of(group)?.name?.as_bytes()).ok()?;
        Name::kept(group, signed).ok()
    }

    /// Whether a log goes on from the one that was seen last. Entries are only ever added.
    fn is_continued(&self, group: &str, log: &Log) -> bool {
        self.of(group).is_none_or(|known| {
            known.length == 0 || log.hashes.get(known.length - 1) == Some(&known.hash)
        })
    }

    fn remember(&self, group: &str, log: &Log, name: Option<&Name>) -> Result<()> {
        let newest = self.name_of(group).map_or(0, |known| known.version);
        let mut all = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut known = all.get(group).cloned().unwrap_or_default();
        if log.hashes.len() > known.length {
            known.length = log.hashes.len();
            known.hash = log.hashes.last().cloned().unwrap_or_default();
        }
        if let Some(name) = name.filter(|name| name.version > newest) {
            known.name = Some(BASE64.encode(name.signed.as_bytes()));
        }
        if all.get(group) == Some(&known) {
            return Ok(());
        }
        let mut changed = all.clone();
        changed.insert(group.to_owned(), known);
        self.device.keep(&self.file, PURPOSE, &changed)?;
        *all = changed;
        Ok(())
    }

    fn forget(&self, group: &str) -> Result<()> {
        let mut all = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut changed = all.clone();
        if changed.remove(group).is_some() {
            self.device.keep(&self.file, PURPOSE, &changed)?;
            *all = changed;
        }
        Ok(())
    }

    /// They've logged out: their groups' names are theirs.
    pub fn forget_all(&self) -> Result<()> {
        let mut all = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        all.clear();
        Ok(self.device.keep(&self.file, PURPOSE, &*all)?)
    }
}

/// Everybody's copy of a new key.
struct NewEpoch {
    body: Value,
    epoch: Epoch,
}

impl Inner {
    pub(super) fn opened(&self, id: &str) -> Option<Arc<Opened>> {
        self.groups.lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned()
    }

    /// All of a group that needs checking, in one go. Not for the window's thread: every key and signature is looked at.
    pub(super) fn open(&self, id: &str, detail: Detail) -> Result<Opened> {
        let Detail { row, log, users: people, epochs, latest_epoch, call: _ } = detail;
        let entries = log.iter().map(|entry| LogEntry {
            number: entry.seq,
            record: &entry.record,
            signature: &entry.signature,
        });
        let log = Log::check(id, entries).map_err(|_| Trouble::BadLog)?;
        if !self.memory.is_continued(id, &log) {
            return Err(Trouble::OldLog);
        }
        let mut group = Opened {
            id: id.to_owned(),
            row,
            people,
            problems: Vec::new(),
            log,
            epochs: BTreeMap::new(),
            name: None,
            latest_epoch: latest_epoch.map_or(0, |latest| latest.epoch),
        };
        group.problems = self.problems(&group)?;
        let before = self.opened(id);
        for EpochRow { epoch, log_seq, creator_id: by, envelope } in epochs {
            let then = usize::try_from(log_seq).ok().and_then(|seq| group.log.members_at.get(seq));
            if !then.is_some_and(|then| then.contains(&by) && then.contains(&self.me.id)) {
                continue;
            }
            // Kept from the last time it was opened: only new ones take time.
            if let Some(known) = before.as_ref().and_then(|before| before.epochs.get(&epoch))
                && (known.log_seq, known.by) == (log_seq, by)
            {
                group.epochs.insert(epoch, known.clone());
                continue;
            }
            // One that doesn't open leaves its messages unreadable, and the others as they are.
            let copy = KeyCopy { group: id, epoch, log_seq, by, to: self.me.id };
            let Ok(theirs) = group.encryption_key_of(by) else { continue };
            if let Ok(key) = copy.open(&self.me.encryption, theirs, &envelope) {
                group.epochs.insert(epoch, Epoch { key, log_seq, by });
            }
        }
        group.name = self.name(&group);
        let name = group.name.as_ref().filter(|known| known.is_trusted).map(|known| &known.name);
        self.memory.remember(id, &group.log, name)?;
        Ok(group)
    }

    /// Only of those who are in it now.
    fn problems(&self, group: &Opened) -> Result<Vec<Problem>> {
        let mut problems = Vec::new();
        let mut to_check = Vec::new();
        for (who, identity) in &group.log.members {
            let person = group.person(*who);
            let is_theirs = if *who == self.me.id {
                self.me.public.identity == *identity
            } else {
                person.is_some_and(|person| person.identity_key.as_ref() == Some(identity))
            };
            match person {
                Some(person) if is_theirs && *who != self.me.id => to_check.push(person),
                _ if is_theirs => {}
                _ => problems.push(Problem {
                    person: *who,
                    name: person.map_or_else(|| format!("#{who}"), |person| person.name().into()),
                    can_accept: false,
                }),
            }
        }
        let trusts = self.contacts.check(to_check.iter().copied())?;
        problems.extend(to_check.iter().zip(trusts).filter_map(|(person, trust)| {
            let can_accept = match trust {
                Trust::Trusted | Trust::Verified => return None,
                Trust::Changed => true,
                Trust::Broken => false,
            };
            Some(Problem { person: person.id, name: person.name().into(), can_accept })
        }));
        Ok(problems)
    }

    /// The newest that this device has seen: an older one from the server is left alone, and so is a plain one, which
    /// anybody could've written.
    fn name(&self, group: &Opened) -> Option<KnownName> {
        let read = || {
            let key = group.key(group.row.name_epoch?)?;
            let envelope = group.row.name_ciphertext.as_deref()?;
            key.open_name(envelope, |who| group.log.identity_of(who)).ok()
        };
        let name = (group.row.version() > 0).then(read).flatten();
        let seen = self.memory.name_of(&group.id);
        let trusted = |name| Some(KnownName { name, is_trusted: true });
        match (name, seen) {
            (None, seen) => seen.and_then(trusted),
            // From somebody who's left it may be signed since.
            (Some(name), Some(seen)) if seen.version >= name.version || !group.log.has(name.by) => {
                trusted(seen)
            }
            (Some(name), None) if !group.log.has(name.by) => {
                Some(KnownName { name, is_trusted: false })
            }
            (Some(name), _) => trusted(name),
        }
    }

    /// `members`: each with the encryption key it's for.
    fn new_epoch(
        &self,
        group: &str,
        (epoch, log_seq): (i64, i64),
        members: &[(i64, &str)],
        name: Option<(&SignedName, i64)>,
    ) -> Result<NewEpoch> {
        let bytes = Zeroizing::new(encryption::random::<32>());
        let mut envelopes = Map::new();
        for (to, theirs) in members {
            let copy = KeyCopy { group, epoch, log_seq, by: self.me.id, to: *to };
            let envelope = copy.wrap(&bytes, &self.me.encryption, theirs)?;
            envelopes.insert(to.to_string(), envelope.into());
        }
        let key = EpochKey::new(group, epoch, &bytes);
        let mut body = json!({ "epoch": epoch, "logSeq": log_seq, "envelopes": envelopes });
        if let Some((signed, version)) = name {
            body["name"] = key.seal_name(signed).into();
            body["nameVersion"] = version.into();
        }
        Ok(NewEpoch { body, epoch: Epoch { key, log_seq, by: self.me.id } })
    }

    fn entry(&self, group: &str, log: &Log, change: Change) -> Value {
        let record = Record { by: self.me.id, at: now(), change };
        let (record, signature) = new_record(group, log, &record, &self.me.identity);
        json!({ "record": record, "signature": signature })
    }

    /// An entry that changes who's in it, with the next key if this device can make it.
    fn membership(&self, group: &Opened, change: &Membership) -> Result<Value> {
        let next = group.log.records.len() as i64;
        let (change, mut members) = match change {
            // Whoever leaves can't make the next key, as they'd know it: the next one to send does.
            Membership::Leave => {
                return Ok(json!({ "entry": self.entry(&group.id, &group.log, Change::Left) }));
            }
            Membership::Add(person) => {
                self.trusted(person)?;
                group.refuse_if_problems()?;
                // They have to be able to read it.
                group.name_to_carry()?;
                let keys = person.keys().ok_or(Trouble::Refused)?;
                let added = vec![(person.id, person.encryption_key.as_deref().unwrap_or_default())];
                (Change::Added { who: person.id, key: keys.identity }, added)
            }
            Membership::Remove(who) => (Change::Removed { who: *who }, Vec::new()),
        };
        let gone = if let Change::Removed { who } = change { Some(who) } else { None };
        let is_added = !members.is_empty();
        let mut body = json!({ "entry": self.entry(&group.id, &group.log, change) });
        let name = group.name_to_carry();
        if is_added || (group.problems.is_empty() && name.is_ok()) {
            for who in group.members().filter(|who| Some(*who) != gone) {
                members.push((who, group.encryption_key_of(who)?));
            }
            let at = (group.latest_epoch + 1, next);
            body["epoch"] = self.new_epoch(&group.id, at, &members, name?)?.body;
        }
        Ok(body)
    }

    /// Only somebody whose key is the one it was.
    fn trusted(&self, person: &Person) -> Result<()> {
        let (_, key) = self.contacts.key_of(person)?;
        key.map(drop).ok_or_else(|| Trouble::KeyChanged(person.name().to_owned()))
    }

    fn new_group(&self, id: &str, others: &[Person], name: &str) -> Result<Value> {
        for person in others {
            self.trusted(person)?;
        }
        let mut entries = Vec::new();
        let mut log = Log::default();
        let mut add = |change| -> Result<()> {
            let entry = self.entry(id, &log, change);
            let field = |name: &str| entry[name].as_str().unwrap_or_default();
            log.follow(id, field("record"), field("signature"))?;
            entries.push(entry);
            Ok(())
        };
        add(Change::Created { key: self.me.public.identity.clone() })?;
        let mut members = vec![(self.me.id, self.me.public.encryption.as_str())];
        for person in others {
            let keys = person.keys().ok_or(Trouble::Refused)?;
            add(Change::Added { who: person.id, key: keys.identity })?;
            members.push((person.id, person.encryption_key.as_deref().unwrap_or_default()));
        }
        // Not shown as a rename.
        let first = NewName {
            name,
            picture: None,
            version: 1,
            by: self.me.id,
            is_first: true,
            is_picture: false,
            at: now(),
        };
        let signed = SignedName::new(id, &first, &self.me.identity)?;
        let last = entries.len() as i64 - 1;
        let epoch = self.new_epoch(id, (1, last), &members, Some((&signed, 1)))?;
        Ok(json!({ "id": id, "log": entries, "epoch": epoch.body }))
    }
}

enum Membership {
    Add(Box<Person>),
    Remove(i64),
    Leave,
}

enum NewLook {
    Named(String),
    Pictured(Option<(Picture, String)>),
}

impl Chats {
    /// Asks for a group and checks all of it.
    pub async fn open_group(&self, id: &str) -> Result<Arc<Opened>> {
        let mut is_again = false;
        loop {
            let mut detail: Detail = self.listed(&format!("group-dms/{id}")).await?;
            if let Some(tell) = self.0.calls.get() {
                tell(id, detail.call.take());
            }
            let asked = id.to_owned();
            match self.heavy(move |inner| inner.open(&asked, detail)).await {
                // Another answer, a newer one, may have come in between.
                Err(Trouble::OldLog) if !is_again => is_again = true,
                opened => return Ok(self.keep_open(opened?)),
            }
        }
    }

    /// The key to send with now. If the members have changed since the last, the next one's made first.
    pub(super) async fn epoch_now(&self, mut group: Arc<Opened>) -> Result<(i64, Arc<Opened>)> {
        for _ in 0..ATTEMPTS {
            if let Some(epoch) = group.epoch_now() {
                return Ok((epoch, group));
            }
            group.refuse_if_problems()?;
            let old = group.clone();
            let (number, made) = self
                .heavy(move |inner| {
                    // The server refuses a wrong one.
                    let latest =
                        old.epochs.keys().last().copied().unwrap_or(0).max(old.latest_epoch);
                    let mut members = Vec::new();
                    for who in old.members() {
                        members.push((who, old.encryption_key_of(who)?));
                    }
                    let at = (latest + 1, old.log.records.len() as i64 - 1);
                    let made = inner.new_epoch(&old.id, at, &members, old.name_to_carry()?)?;
                    Ok::<_, Trouble>((latest + 1, made))
                })
                .await?;
            let NewEpoch { body, epoch } = made;
            let sent =
                self.0.server.post(format!("group-dms/{}/epochs", group.id), &body).done().await;
            match sent.map_err(Trouble::from) {
                Ok(()) => {
                    let mut renewed = Opened::clone(&group);
                    renewed.epochs.insert(number, epoch);
                    renewed.latest_epoch = number;
                    return Ok((number, self.keep_open(renewed)));
                }
                // Somebody else made it first, or they've changed again.
                Err(trouble) if trouble.is_conflict() => group = self.open_group(&group.id).await?,
                Err(trouble) => return Err(trouble),
            }
        }
        Err(Trouble::KeepsChanging)
    }

    /// With at least two others. Gives its id.
    pub async fn new_group(&self, others: Vec<Person>, name: &str) -> Result<String> {
        let (id, name) = (encryption::uuid(), name.to_owned());
        let made = id.clone();
        let body = self.heavy(move |inner| inner.new_group(&id, &others, &name)).await?;
        self.0.server.post("group-dms", &body).done().await?;
        Ok(made)
    }

    async fn change_members(&self, id: &str, change: Membership) -> Result<()> {
        let change = Arc::new(change);
        for _ in 0..ATTEMPTS {
            let group = self.open_group(id).await?;
            let change = change.clone();
            let body = self.heavy(move |inner| inner.membership(&group, &change)).await?;
            let sent = self.0.server.post(format!("group-dms/{id}/log"), &body).done().await;
            match sent.map_err(Trouble::from) {
                Err(trouble) if trouble.is_conflict() => {}
                sent => return sent,
            }
        }
        Err(Trouble::KeepsChanging)
    }

    pub async fn add_to_group(&self, id: &str, person: Person) -> Result<()> {
        self.change_members(id, Membership::Add(Box::new(person))).await
    }

    /// Only its owner can.
    pub async fn remove_from_group(&self, id: &str, person: i64) -> Result<()> {
        self.change_members(id, Membership::Remove(person)).await
    }

    pub async fn leave_group(&self, id: &str) -> Result<()> {
        self.change_members(id, Membership::Leave).await?;
        self.forget_group(id).await
    }

    /// We aren't in it any more.
    pub async fn forget_group(&self, id: &str) -> Result<()> {
        self.0.groups.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        let id = id.to_owned();
        self.heavy(move |inner| inner.memory.forget(&id)).await
    }

    /// A signed record of leaving it, for deleting the account.
    pub async fn leaving(&self, id: &str) -> Result<Value> {
        let group = self.open_group(id).await?;
        Ok(self.heavy(move |inner| inner.entry(&group.id, &group.log, Change::Left)).await)
    }

    /// Empty for none.
    pub async fn rename_group(&self, id: &str, name: &str) -> Result<()> {
        self.change_look(id, NewLook::Named(name.to_owned())).await
    }

    /// `picture`: cut and made small already. None takes it away.
    pub async fn set_group_picture(&self, id: &str, picture: Option<Vec<u8>>) -> Result<()> {
        let group = id.to_owned();
        // Encrypted once, so that trying again names the same one.
        let sealed = self.heavy(move |_| picture.map(|bytes| Picture::seal(&group, &bytes))).await;
        self.change_look(id, NewLook::Pictured(sealed)).await
    }

    /// What isn't changed is taken over from the record there is, so that has to be readable.
    async fn change_look(&self, id: &str, new: NewLook) -> Result<()> {
        let new = Arc::new(new);
        let mut group = self.open_group(id).await?;
        for _ in 0..ATTEMPTS {
            let (epoch, now_open) = self.epoch_now(group).await?;
            group = now_open;
            let (old, new) = (group.clone(), new.clone());
            let body = self.heavy(move |inner| inner.look(&old, epoch, &new)).await?;
            let request = self.0.server.ask(Method::PATCH, format!("group-dms/{id}")).with(&body);
            match request.done().await.map_err(Trouble::from) {
                Err(trouble) if trouble.is_conflict() => group = self.open_group(id).await?,
                sent => return sent,
            }
        }
        Err(Trouble::KeepsChanging)
    }

    /// A group's name and picture for the list of conversations: usually without asking for anything. The name's
    /// empty if it has none; None if it can't be read.
    pub async fn group_look(&self, row: &GroupRow) -> Result<Option<(String, Option<Picture>)>> {
        let known = self.0.memory.name_of(&row.id);
        if let Some(name) = known.filter(|name| name.version >= row.version()) {
            return Ok(Some((name.name, name.picture)));
        }
        if row.version() == 0 {
            return Ok(Some((String::new(), None)));
        }
        let group = self.open_group(&row.id).await?;
        Ok(group.name().map(|name| (name.to_owned(), group.picture().cloned())))
    }

    /// The picture itself.
    pub async fn group_picture(&self, id: &str, picture: Picture) -> Result<Vec<u8>> {
        #[derive(Deserialize)]
        struct Sealed {
            data: String,
        }
        let path = format!("group-dms/{id}/pictures/{}", picture.id());
        let Sealed { data } = self.0.server.get(path).send().await?;
        let id = id.to_owned();
        Ok(self.heavy(move |_| picture.open(&id, &data)).await?)
    }
}

impl Inner {
    fn look(&self, group: &Opened, epoch: i64, new: &NewLook) -> Result<Value> {
        let trusted = group.name.as_ref().filter(|known| known.is_trusted).map(|known| &known.name);
        let is_picture = matches!(new, NewLook::Pictured(_));
        // One that isn't trusted is dropped, rather than signed by us.
        let is_unknown = group.name.is_none() && group.row.version() > 0;
        let has_other_picture = group.row.picture_id.is_some()
            && trusted.is_some_and(|name| {
                name.picture.as_ref().map(Picture::id) != group.row.picture_id.as_deref()
            });
        if is_unknown && (is_picture || group.row.picture_id.is_some())
            || !is_picture && has_other_picture
        {
            return Err(Trouble::CantReadName);
        }
        let (name, picture, data) = match new {
            NewLook::Named(name) => {
                (name.as_str(), trusted.and_then(|name| name.picture.as_ref()), None)
            }
            NewLook::Pictured(picture) => (
                trusted.map_or("", |name| name.name.as_str()),
                picture.as_ref().map(|(picture, _)| picture),
                picture.as_ref().map(|(_, data)| data),
            ),
        };
        let version = group.row.version() + 1;
        let new = NewName {
            name,
            picture,
            version,
            by: self.me.id,
            is_first: false,
            is_picture,
            at: now(),
        };
        let signed = SignedName::new(&group.id, &new, &self.me.identity)?;
        let key = group.key(epoch).ok_or(Trouble::Refused)?;
        let mut body = json!({
            "name": key.seal_name(&signed),
            "epoch": epoch,
            "version": version,
            "initial": false,
            "pictureId": picture.map(Picture::id),
        });
        if let Some(data) = data {
            body["picture"] = data.as_str().into();
        }
        Ok(body)
    }
}
