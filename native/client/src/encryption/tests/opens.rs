use opaque_ke::{
    CredentialFinalization, CredentialRequest, RegistrationRequest, ServerLogin,
    ServerLoginStartParameters, ServerRegistration, ServerSetup,
};

use super::super::password::{Login, NewPassword, Registered, Suite, System};
use super::*;
use crate::attachment::{Address, Whole};

pub(super) struct Input<'a>(pub &'a Value);

impl<'a> Input<'a> {
    fn text(&self, name: &str) -> &'a str {
        self.0[name].as_str().unwrap_or_else(|| panic!("{name} is text"))
    }

    fn number(&self, name: &str) -> i64 {
        self.0[name].as_i64().unwrap_or_else(|| panic!("{name} is a number"))
    }

    fn numbers(&self, one: &str, other: &str) -> (i64, i64) {
        (self.number(one), self.number(other))
    }

    fn of(&self, name: &str) -> Input<'a> {
        Input(&self.0[name])
    }

    fn mine(&self) -> Result<EncryptionKey> {
        EncryptionKey::from_text(self.of("keys").text("mine"))
    }

    fn theirs(&self) -> &'a str {
        self.of("keys").text("theirs")
    }

    fn conversation(&self) -> Result<Conversation> {
        Conversation::with(&self.mine()?, self.theirs())
    }

    fn epoch(&self) -> Result<EpochKey> {
        let key = decode_exact(self.text("key"))?;
        Ok(EpochKey::new(self.text("groupId"), self.number("epoch"), &key))
    }

    fn links(&self) -> Links {
        Links { reply_to: self.0["replyTo"].as_i64(), edit_of: self.0["editOf"].as_i64() }
    }

    fn identity(&self) -> Option<&'a str> {
        self.0["identityKey"].as_str()
    }

    fn post_quantum(&self) -> PostQuantumPublic {
        PostQuantumPublic {
            kem: self.text("kemKey").into(),
            signing_hash: self.text("sigKeyHash").into(),
        }
    }
}

pub(super) fn whole(backup: &Backup) -> Value {
    serde_json::from_str(backup.json()).unwrap()
}

/// `signed`, `verified`, as today's app has it.
fn checked(signature: Signature) -> (bool, Value) {
    match signature {
        Signature::Right => (true, true.into()),
        Signature::Wrong => (true, false.into()),
        Signature::Missing => (false, false.into()),
        Signature::Unchecked => (true, Value::Null),
    }
}

/// Secrets with only this one given.
fn secrets(name: &str, given: &str) -> Result<PostQuantumSecrets> {
    let mut pq = json!({
        "v": 1,
        "kemSeed": encode(&random::<64>()),
        "selfSecret": encode(&random::<32>()),
        "sigSeed": encode(&random::<32>()),
    });
    pq[name] = given.into();
    secrets_in(&json!({ "private": { "pq": pq } }))?.ok_or(Refused)
}

fn secrets_in(keys: &Value) -> Result<Option<PostQuantumSecrets>> {
    PostQuantumSecrets::of(&Backup::from_json(keys.to_string().into())?)
}

/// What this app answers to a case. None: those of attachments' pieces, which `attachment/tests.rs` answers.
pub(super) fn answer(kind: &str, input: &Input) -> Option<Result<Value>> {
    let answer = || -> Result<Value> {
        let envelope = || input.text("envelope");
        Ok(match kind {
            "encryptionKey.verify" => verify_encryption_key(&PublicKeys {
                identity: input.text("identityKey").into(),
                encryption: input.text("encryptionKey").into(),
                signature: input.text("encryptionKeySignature").into(),
            })
            .into(),
            "keyBackup.open" => {
                whole(&Backup::open(input.text("exportKey"), input.text("backup"))?)
            }
            "recoveryBackup.open" => {
                let code = RecoveryCode::read(input.text("code")).ok_or(Refused)?;
                whole(&code.open(input.text("backup"))?)
            }
            "recoveryCode.normalize" => {
                RecoveryCode::read(input.text("text")).map(|code| code.plain().to_owned()).into()
            }
            "recoveryCode.auth" => {
                let code = RecoveryCode::read(input.text("code")).ok_or(Refused)?;
                json!({ "auth": code.proof(), "verifier": code.verifier() })
            }
            "safetyNumber" => {
                let of = |name| (input.of(name).number("id"), input.of(name).text("identityKey"));
                safety_number(of("a"), of("b"))?.into()
            }
            "opaque.login" => {
                let export_key = log_in(
                    input.text("serverSetup"),
                    input.text("registrationRecord"),
                    input.text("userIdentifier"),
                    input.text("password"),
                )?;
                json!({ "exportKey": export_key })
            }

            "dm.open" => {
                let conversation = match input.0["purpose"].as_str() {
                    Some("notes") => Conversation::notes(&input.mine()?)?,
                    _ => input.conversation()?,
                };
                let people = input.numbers("senderId", "recipientId");
                let (text, sent) = conversation.open(people, envelope())?;
                json!({ "text": text, "sent": sent_json(&sent) })
            }
            "message.misplaced" => {
                let (sent, row) = (input.of("sent"), input.of("row"));
                if sent.0.is_null() {
                    return Ok(false.into());
                }
                let edited = row.number("edited") == 1;
                let at = if edited {
                    row.0["edited_at"].as_i64()
                } else {
                    Some(row.number("timestamp"))
                };
                let sent =
                    Sent { id: sent.text("id").into(), at: sent.number("at"), links: sent.links() };
                let row = Row {
                    id: row.number("id"),
                    reply_to: row.0["parent_message_id"].as_i64(),
                    edited,
                    at: at.or(input.0["now"].as_i64()),
                };
                (!sent.fits(&row)).into()
            }
            "message.repeated" => {
                let mut rows = input.0["rows"].as_array().unwrap().clone();
                let sent = rows.iter().filter_map(|row| {
                    Some((row["id"].as_i64().unwrap(), row["sent_id"].as_str()?))
                });
                let copies = copies(sent);
                for row in &mut rows {
                    if copies.contains(&row["id"].as_i64().unwrap()) {
                        row["misplaced"] = true.into();
                    }
                }
                rows.into()
            }
            "reaction.open" => {
                let (message, by) = input.numbers("messageId", "reactorId");
                let people = input.numbers("senderId", "recipientId");
                input.conversation()?.open_reaction(message, by, people, envelope())?.into()
            }
            "callKey.open" => {
                let (from, to) = input.numbers("callerId", "calleeId");
                let call = input.text("callId");
                encode(&input.conversation()?.open_call_key(call, from, to, envelope())?).into()
            }
            "dictionary.open" => {
                OwnKeys::new(&input.mine()?, input.number("userId"))?.open_words(envelope())?.into()
            }
            "emojiUsage.open" => {
                let keys = OwnKeys::new(&input.mine()?, input.number("userId"))?;
                let EmojiUsage { counts, reactions, tone } = keys.open_emoji(envelope())?;
                json!({ "counts": by_id(counts), "reactions": by_id(reactions), "tone": tone })
            }

            "groupLog.verify" => {
                let entries = input.0["entries"].as_array().unwrap().iter().map(|entry| {
                    let entry = Input(entry);
                    LogEntry {
                        number: entry.number("seq"),
                        record: entry.text("record"),
                        signature: entry.text("signature"),
                    }
                });
                let log = Log::check(input.text("groupId"), entries)?;
                json!({
                    "members": log.members, "identityKeys": log.identities, "ownerId": log.owner,
                    "membersAt": log.members_at, "nextSeq": log.records.len(),
                    "prevHash": log.hashes.last(), "hashes": log.hashes,
                })
            }
            "groupKey.unwrap" => {
                let copy = KeyCopy {
                    group: input.text("groupId"),
                    epoch: input.number("epoch"),
                    log_seq: input.number("logSeq"),
                    by: input.number("creatorId"),
                    to: input.number("memberId"),
                };
                let key = copy.open(&input.mine()?, input.theirs(), envelope())?;
                text(key.key.open_as("v1.", "probe", input.text("probe"))?).into()
            }
            "groupMessage.open" => {
                let by = input.number("senderId");
                let Opened { text, signature, sent } =
                    input.epoch()?.open_message(by, input.links(), input.identity(), envelope())?;
                let (signed, verified) = checked(signature);
                let sent = sent_json(&sent);
                json!({ "text": text, "signed": signed, "verified": verified, "sent": sent })
            }
            "groupReaction.open" => {
                let (message, by) = input.numbers("messageId", "reactorId");
                let opened =
                    input.epoch()?.open_reaction(message, by, input.identity(), envelope())?;
                let (signed, verified) = checked(opened.1);
                json!({ "emoji": opened.0, "signed": signed, "verified": verified })
            }
            "groupCallKey.open" => {
                let (call, by) = (input.text("callId"), input.number("callerId"));
                let identity = input.identity().ok_or(Refused)?;
                encode(&*input.epoch()?.open_call_key(call, by, identity, envelope())?).into()
            }
            "groupName.open" => {
                let identities = &input.0["identityKeys"];
                let name = input
                    .epoch()?
                    .open_name(envelope(), |id| identities[id.to_string()].as_str())?;
                json!({
                    "name": name.name, "version": name.version, "renamerId": name.by,
                    "initial": name.is_first, "at": name.at,
                    "picture": name.picture.as_ref().map(picture_json),
                    "change": if name.is_picture { "picture" } else { "name" },
                })
            }
            "groupName.clean" => clean_name(input.text("name")).into(),
            "groupPicture.open" => {
                let picture = input.of("picture");
                let picture = Picture::new(picture.text("id"), picture.text("key"))?;
                encode(&picture.open(input.text("groupId"), input.text("data"))?).into()
            }

            "links.in" => links_in(input.text("text")).into(),
            "dmPreviews.open" => embed_json(&input.conversation()?.open_previews(
                input.number("messageId"),
                input.numbers("senderId", "recipientId"),
                input.text("content"),
                input.text("text"),
                envelope(),
            )),
            "groupPreviews.open" => embed_json(&input.epoch()?.open_previews(
                input.number("messageId"),
                input.number("senderId"),
                input.text("identityKey"),
                input.text("content"),
                input.text("text"),
                envelope(),
            )),

            "attachment.parseUrl" => {
                Address::read(input.text("url")).as_ref().map_or(Value::Null, address_json)
            }
            "attachment.openV1" => open_whole(Whole::File, input)?,
            "attachment.openThumbnail" => open_whole(Whole::Thumbnail, input)?,
            "attachment.openPoster" => open_whole(Whole::Poster, input)?,

            "pqKeys.public" => {
                let keys = json!({ "private": { "pq": input.0["secrets"] } });
                let PostQuantumPublic { kem, signing_hash } =
                    secrets_in(&keys)?.ok_or(Refused)?.public()?;
                json!({ "kemKey": kem, "sigKeyHash": signing_hash })
            }
            "pqKeys.verify" => input
                .post_quantum()
                .verify(input.text("identityKey"), input.text("pqKeysSignature"))
                .into(),
            "pqKeys.in" => {
                let there = secrets_in(&input.0["userKeys"])?;
                there.map_or(Value::Null, |_| input.0["userKeys"]["private"]["pq"].clone())
            }
            "kemKey.hash" => kem_key_hash(input.text("kemKey"))?.into(),
            "selfKey.open" => {
                let purposes = [OwnPurpose::Notes, OwnPurpose::Words, OwnPurpose::Emoji];
                let purpose = purposes
                    .into_iter()
                    .find(|purpose| purpose.second_version() == input.text("purpose"))
                    .ok_or(Refused)?;
                let secrets = secrets("selfSecret", input.text("selfSecret"))?;
                text(secrets.own_key(purpose).open_as("v1.", "probe", envelope())?).into()
            }
            "hybridKey.unwrap" => {
                let context = epoch_context(
                    input.numbers("userA", "userB"),
                    input.number("epoch"),
                    input.number("creatorId"),
                    input.number("memberId"),
                );
                let wrapping =
                    Wrapping { mine: &input.mine()?, theirs: input.theirs(), context: &context };
                let secrets = secrets("kemSeed", input.text("kemSeed"))?;
                encode(&*wrapping.open(&secrets, envelope())?).into()
            }
            other => panic!("nothing opens {other}"),
        })
    };
    let is_elsewhere = matches!(kind, "attachment.open" | "attachment.openRange");
    (!is_elsewhere).then(answer)
}

fn open_whole(whole: Whole, input: &Input) -> Result<Value> {
    let stored = decode(input.text("data"))?;
    Ok(encode(&whole.open(input.text("key"), stored).map_err(|_| Refused)?).into())
}

pub(super) fn picture_json(picture: &Picture) -> Value {
    json!({ "id": picture.id(), "key": encode(&*picture.key) })
}

pub(super) fn address_json(address: &Address) -> Value {
    let mut json = json!({
        "version": if address.nonce.is_some() { 2 } else { 1 },
        "fileUrl": address.url,
        "key": address.key,
        "type": address.kind,
        "size": address.size,
        "width": address.shape.map(|(width, _)| width),
        "height": address.shape.map(|(_, height)| height),
        "spoiler": address.is_spoiler,
        "posterUrl": address.poster,
        "pages": address.pages,
    });
    if let Some(nonce) = &address.nonce {
        json["nonce"] = nonce.as_str().into();
        json["duration"] = address.length.map_or(Value::Null, |length| {
            // JSON from JavaScript has no 3.0.
            if length.fract() == 0. { (length as u64).into() } else { length.into() }
        });
        json["voice"] = address.voice.is_some().into();
        json["waveform"] = address.voice.iter().flatten().next().map(|bytes| encode(bytes)).into();
    }
    json
}

fn url_safe(bytes: &[u8]) -> String {
    data_encoding::BASE64URL_NOPAD.encode(bytes)
}

/// Logs in to a server made of the same library, with what today's server keeps.
fn log_in(setup: &str, record: &str, name: &str, password: &str) -> Result<String> {
    let bytes = |text: &str| decode(text).unwrap();
    let setup = ServerSetup::<Suite>::deserialize(&bytes(setup)).unwrap();
    let record = Some(ServerRegistration::<Suite>::deserialize(&bytes(record)).unwrap());
    let login = Login::start(password)?;
    let request = CredentialRequest::deserialize(&bytes(&login.request)).unwrap();
    let with = ServerLoginStartParameters::default();
    let started =
        ServerLogin::start(&mut System, &setup, record, request, name.as_bytes(), with).unwrap();
    let done = login.finish(&url_safe(&started.message.serialize()))?;
    let finish = CredentialFinalization::deserialize(&bytes(&done.finish)).unwrap();
    let session = started.state.finish(finish).unwrap();
    assert_eq!(session.session_key.as_slice(), bytes(&done.session_key));
    Ok(done.export_key.to_string())
}

/// A new account at such a server: its secret, what it keeps of the account, and the export key.
pub(super) fn sign_up(name: &str, password: &str) -> (String, String, String) {
    let setup = ServerSetup::<Suite>::new(&mut System);
    let new = NewPassword::start(password).unwrap();
    let request = RegistrationRequest::deserialize(&decode(&new.request).unwrap()).unwrap();
    let response = ServerRegistration::<Suite>::start(&setup, request, name.as_bytes()).unwrap();
    let Registered { record, export_key } =
        new.finish(&url_safe(&response.message.serialize())).unwrap();
    (url_safe(&setup.serialize()), record, export_key.to_string())
}

#[test]
fn answers_as_todays_app_does() {
    let vectors = vectors();
    let mut answered = 0;
    let mut wrong = Vec::new();
    for case in vectors["cases"].as_array().unwrap() {
        let Some(got) = answer(case["open"].as_str().unwrap(), &Input(&case["input"])) else {
            continue;
        };
        answered += 1;
        let expected = case.get("result").cloned().ok_or(Refused);
        if got != expected {
            wrong.push(format!("{}: {got:?}\n  not {expected:?}", case["name"]));
        }
    }
    assert!(wrong.is_empty(), "{} of {answered}:\n{}", wrong.len(), wrong.join("\n"));
    assert!(answered > 250, "only {answered}");
}

/// As today's app has them.
pub(super) fn by_id(counts: Vec<(String, i64)>) -> serde_json::Map<String, Value> {
    counts.into_iter().map(|(id, uses)| (id, uses.into())).collect()
}
