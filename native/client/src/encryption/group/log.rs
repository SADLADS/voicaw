//! Who's in a group. Every change is a record its author signs, with the hash of the one before, so the server can't
//! let anybody in, or leave somebody out, without everybody's app noticing.

use sha2::{Digest, Sha256};

use super::super::account::{IdentityKey, verify};
use super::super::json::{Fields, or_null, parse, quoted};
use super::super::{Refused, Result, decode, encode};

const PURPOSE: &str = "voicaw/group-log/v1";
pub const MAX_MEMBERS: usize = 10;

/// As the server keeps it.
#[derive(Clone, Copy, Debug)]
pub struct LogEntry<'a> {
    pub number: i64,
    pub record: &'a str,
    pub signature: &'a str,
}

/// With the identity key of whoever comes in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Created {
        key: String,
    },
    Added {
        who: i64,
        key: String,
    },
    /// Only the owner can.
    Removed {
        who: i64,
    },
    Left,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub by: i64,
    /// In seconds.
    pub at: i64,
    pub change: Change,
}

/// The whole log, checked.
#[derive(Clone, Debug, Default)]
pub struct Log {
    /// Who's in it now, and their identity keys.
    pub members: Vec<(i64, String)>,
    /// None once they've left.
    pub owner: Option<i64>,
    /// Of everybody who ever was in it, the latest.
    pub identities: Vec<(i64, String)>,
    pub records: Vec<Record>,
    /// Who was in it after each entry.
    pub members_at: Vec<Vec<i64>>,
    /// Of the log up to each entry.
    pub hashes: Vec<String>,
}

fn key_of(keys: &[(i64, String)], who: i64) -> Option<&str> {
    keys.iter().find(|(id, _)| *id == who).map(|(_, key)| key.as_str())
}

/// The next entry of a group's log, and its signature. `before`: the log so far.
pub fn new_record(
    group: &str,
    before: &Log,
    record: &Record,
    me: &IdentityKey,
) -> (String, String) {
    let (kind, who, key) = match &record.change {
        Change::Created { key } => ("create", None, Some(key)),
        Change::Added { who, key } => ("add", Some(*who), Some(key)),
        Change::Removed { who } => ("remove", Some(*who), None),
        Change::Left => ("leave", Some(record.by), None),
    };
    let json = format!(
        r#"{{"v":1,"group":{},"seq":{},"prev":{},"type":"{kind}","actor":{},"target":{},"targetIdentityKey":{},"at":{}}}"#,
        quoted(group),
        before.records.len(),
        or_null(before.hashes.last().map(|hash| quoted(hash))),
        record.by,
        or_null(who),
        or_null(key.map(|key| quoted(key))),
        record.at,
    );
    let signature = encode(&me.sign(PURPOSE, json.as_bytes()));
    (json, signature)
}

impl Log {
    /// Goes through all of it. Refused if anything isn't as it has to be.
    pub fn check<'a>(group: &str, entries: impl IntoIterator<Item = LogEntry<'a>>) -> Result<Self> {
        let mut log = Self::default();
        for entry in entries {
            log.add(group, &entry)?;
        }
        if log.records.is_empty() { Err(Refused) } else { Ok(log) }
    }

    /// Whether an entry of our own can follow, before it's sent.
    pub fn follow(&mut self, group: &str, record: &str, signature: &str) -> Result<()> {
        self.add(group, &LogEntry { number: self.records.len() as i64, record, signature })
    }

    pub fn identity_of(&self, who: i64) -> Option<&str> {
        key_of(&self.identities, who)
    }

    pub fn has(&self, who: i64) -> bool {
        key_of(&self.members, who).is_some()
    }

    fn add(&mut self, group: &str, entry: &LogEntry) -> Result<()> {
        let json = parse(entry.record).ok_or(Refused)?;
        let number = self.records.len() as i64;
        let follows = match self.hashes.last() {
            Some(hash) => json.text("prev")? == hash,
            None => json.is_null("prev"),
        };
        let in_place = json.whole("v")? == 1
            && json.text("group")? == group
            && json.whole("seq")? == number
            && entry.number == number;
        if !follows || !in_place {
            return Err(Refused);
        }
        let by = json.whole("actor")?;
        let key =
            || json.text("targetIdentityKey").ok().filter(|key| !key.is_empty()).ok_or(Refused);
        let change = match json.text("type")? {
            "create" if number == 0 && json.is_null("target") => {
                Change::Created { key: key()?.into() }
            }
            "add" => Change::Added { who: json.whole("target")?, key: key()?.into() },
            "remove" => Change::Removed { who: json.whole("target")? },
            "leave" if json.whole("target")? == by => Change::Left,
            _ => return Err(Refused),
        };
        let signer = match &change {
            Change::Created { key } => key,
            _ => key_of(&self.members, by).ok_or(Refused)?,
        };
        let allowed = match change {
            Change::Created { .. } | Change::Left => true,
            Change::Added { who, .. } => !self.has(who) && self.members.len() < MAX_MEMBERS,
            Change::Removed { who } => self.owner == Some(by) && self.has(who) && who != by,
        };
        if !allowed || !verify(signer, PURPOSE, entry.record.as_bytes(), &decode(entry.signature)?)
        {
            return Err(Refused);
        }
        match &change {
            Change::Created { key } => {
                self.owner = Some(by);
                self.enters(by, key);
            }
            Change::Added { who, key } => self.enters(*who, key),
            Change::Removed { who } => self.goes(*who),
            Change::Left => self.goes(by),
        }
        self.members_at.push(self.members.iter().map(|(id, _)| *id).collect());
        self.records.push(Record { by, at: json.whole("at")?, change });
        let hash =
            Sha256::new_with_prefix(entry.record).chain_update("\n").chain_update(entry.signature);
        self.hashes.push(encode(&hash.finalize()));
        Ok(())
    }

    fn enters(&mut self, who: i64, key: &str) {
        self.members.push((who, key.to_owned()));
        match self.identities.iter_mut().find(|(id, _)| *id == who) {
            Some((_, before)) => key.clone_into(before),
            None => self.identities.push((who, key.to_owned())),
        }
    }

    fn goes(&mut self, who: i64) {
        self.members.retain(|(id, _)| *id != who);
        self.owner = self.owner.filter(|owner| *owner != who);
    }
}
