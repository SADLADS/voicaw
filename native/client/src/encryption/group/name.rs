//! A group's name and picture: a record that who changed it signs, encrypted with the group's key. Whoever makes the
//! next key encrypts the same record again, so it stays theirs.

use zeroize::Zeroizing;

use super::super::account::{IdentityKey, verify};
use super::super::json::{Fields, Value, parse, quoted};
use super::super::key::Key;
use super::super::{Refused, Result, decode_exact, encode, is_space, random, text, uuid};
use super::{EpochKey, SIGNATURE};

const PURPOSE: &str = "voicaw/group-name-sig/v1";
/// Every record's as long, so that it doesn't tell how long the name is.
const LENGTH: usize = 768;
/// In characters.
pub const MAX_NAME: usize = 100;

/// Where a group's picture is, and what opens it.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    id: String,
    pub(in crate::encryption) key: Zeroizing<[u8; 32]>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({})", self.id)
    }
}

/// To be signed.
#[derive(Clone, Debug)]
pub struct NewName<'a> {
    pub name: &'a str,
    pub picture: Option<&'a Picture>,
    /// Counts changes, from 1.
    pub version: i64,
    pub by: i64,
    /// Set when the group was made, so nobody changed it.
    pub is_first: bool,
    /// Whether it's the picture that's new, not the name.
    pub is_picture: bool,
    pub at: i64,
}

/// The record and its signature, which stay the same from key to key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedName(Zeroizing<Vec<u8>>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    pub name: String,
    pub picture: Option<Picture>,
    pub version: i64,
    pub by: i64,
    pub is_first: bool,
    pub is_picture: bool,
    pub at: i64,
    pub signed: SignedName,
}

/// What a name can be: on one line, no more than [`MAX_NAME`] characters.
pub fn clean_name(name: &str) -> String {
    let trim = |name: &str| name.trim_matches(is_space).to_owned();
    let name: String = name.chars().filter(|c| !c.is_ascii_control()).collect();
    trim(&trim(&name).chars().take(MAX_NAME).collect::<String>())
}

fn is_uuid(id: &str) -> bool {
    let is_right = |(at, byte): (usize, u8)| match at {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
    };
    id.len() == 36 && id.bytes().enumerate().all(is_right)
}

impl Picture {
    pub fn new(id: &str, key: &str) -> Result<Self> {
        let picture = Self { id: id.to_owned(), key: Zeroizing::new(decode_exact(key)?) };
        if is_uuid(id) { Ok(picture) } else { Err(Refused) }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    fn context(&self, group: &str) -> String {
        format!("voicaw/group-picture/v1|{group}|{}", self.id)
    }

    /// Encrypts a new picture (a file's bytes) with a key of its own. What to give the server, and what goes in the name.
    pub fn seal(group: &str, bytes: &[u8]) -> (Self, String) {
        let picture = Self { id: uuid(), key: Zeroizing::new(random()) };
        let sealed = Key::new(&picture.key).seal_as("v1.", &picture.context(group), bytes);
        (picture, sealed)
    }

    pub fn open(&self, group: &str, sealed: &str) -> Result<Vec<u8>> {
        Key::new(&self.key).open_as("v1.", &self.context(group), sealed)
    }
}

impl SignedName {
    /// To keep, encrypted: it has the picture's key.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Refused if it's too long for a record.
    pub fn new(group: &str, new: &NewName, me: &IdentityKey) -> Result<Self> {
        let picture = new.picture.map_or_else(
            || "null".into(),
            |Picture { id, key }| format!(r#"{{"id":"{id}","key":"{}"}}"#, encode(&**key)),
        );
        let json = format!(
            r#"{{"v":1,"group":{},"version":{},"renamer":{},"name":{},"initial":{},"at":{},"picture":{picture},"change":"{}"}}"#,
            quoted(group),
            new.version,
            new.by,
            quoted(&clean_name(new.name)),
            new.is_first,
            new.at,
            if new.is_picture { "picture" } else { "name" },
        );
        let mut record = json.into_bytes();
        if record.len() > LENGTH {
            return Err(Refused);
        }
        record.resize(LENGTH, 0);
        Ok(Self(Zeroizing::new([&me.sign(PURPOSE, &record)[..], &record].concat())))
    }
}

impl Name {
    /// One that was checked when it came, and kept since ([`SignedName::as_bytes`]).
    pub fn kept(group: &str, signed: Vec<u8>) -> Result<Self> {
        let signed = Zeroizing::new(signed);
        let (_, record) = signed.split_at_checked(SIGNATURE).ok_or(Refused)?;
        let end = record.iter().position(|byte| *byte == 0).unwrap_or(record.len());
        let json = Zeroizing::new(text(record[..end].to_vec()));
        let json = parse(&json).ok_or(Refused)?;
        let (version, by) = (json.whole("version")?, json.whole("renamer")?);
        if json.whole("v")? != 1 || json.text("group")? != group || version < 1 {
            return Err(Refused);
        }
        let picture = match json.get("picture") {
            None | Some(Value::Bare("null")) => None,
            Some(picture) => Some(Picture::new(picture.text("id")?, picture.text("key")?)?),
        };
        Ok(Self {
            name: json.text("name")?.to_owned(),
            picture,
            version,
            by,
            is_first: matches!(json.get("initial"), Some(Value::Bare("true"))),
            is_picture: json.text("change") == Ok("picture"),
            at: json.whole("at")?,
            signed: SignedName(signed),
        })
    }
}

impl EpochKey {
    fn name_context(&self) -> String {
        format!("voicaw/group-name/v1|{}|{}", self.group, self.epoch)
    }

    pub fn seal_name(&self, name: &SignedName) -> String {
        self.key.seal_as("v1.", &self.name_context(), &name.0)
    }

    /// `identity_of`: somebody's identity key by the group's checked log. Whoever's left could still make one
    /// with the server: whether they're in the group is for the caller to see.
    pub fn open_name<'a>(
        &self,
        envelope: &str,
        identity_of: impl FnOnce(i64) -> Option<&'a str>,
    ) -> Result<Name> {
        let signed = self.key.open_as("v1.", &self.name_context(), envelope)?;
        let name = Name::kept(&self.group, signed)?;
        let (signature, record) = name.signed.0.split_at(SIGNATURE);
        let identity = identity_of(name.by).ok_or(Refused)?;
        if verify(identity, PURPOSE, record, signature) { Ok(name) } else { Err(Refused) }
    }
}
