//! Held to today's app, both ways: `opens` answers its cases (`vectors/crypto.mjs`) as it does, and `makes` writes
//! cases of our own for it to answer (`vectors/read.mjs`, from `check.sh`).

mod makes;
mod opens;

use std::fs;

use serde_json::{Value, json};

use super::account::{Backup, EncryptionKey, IdentityKey};
use super::*;

const VECTORS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/data/crypto.json");

fn vectors() -> Value {
    serde_json::from_str(&fs::read_to_string(VECTORS).unwrap()).unwrap()
}

/// Somebody with new keys.
struct Person {
    id: i64,
    backup: Backup,
    keys: PublicKeys,
    identity: IdentityKey,
    encryption: EncryptionKey,
}

fn person(id: i64) -> Person {
    let backup = Backup::new().unwrap();
    Person {
        id,
        keys: backup.public().unwrap(),
        identity: backup.identity().unwrap(),
        encryption: backup.encryption().unwrap(),
        backup,
    }
}

fn embed_json(embeds: &[Embed]) -> Value {
    let embeds: Vec<Value> =
        embeds.iter().map(|embed| serde_json::from_str(&embed.json()).unwrap()).collect();
    if embeds.is_empty() { Value::Null } else { embeds.into() }
}

fn sent_json(sent: &Option<Sent>) -> Value {
    sent.as_ref().map_or(Value::Null, |Sent { id, at, links }| {
        json!({ "id": id, "at": at, "replyTo": links.reply_to, "editOf": links.edit_of })
    })
}

#[test]
fn base64_as_atob_reads_it() {
    let read = |text| decode(text).ok();
    assert_eq!(read("-_-_"), read("+/+/"));
    for right in ["", "TWE", "TWE=", "TW", "TW==", "TW=", "T W ", "TX"] {
        assert!(read(right).is_some(), "{right:?}");
    }
    for wrong in ["T", "=", "==", "TWE==", "TWFu=", " TW", " TW=", "T W E =", "TW.=", "T=W=", "é"]
    {
        assert!(read(wrong).is_none(), "{wrong:?}");
    }
}
