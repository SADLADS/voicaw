use std::path::Path;

use sha2::{Digest, Sha256};

use super::opens::{Input, address_json, answer, by_id, picture_json, whole};
use super::*;
use crate::attachment::{Address, PIECE, Sealer};

const GROUP: &str = "6f1c2f1e-3b0a-4d55-9f0e-2b7a5e1d9c44";
const NOW: i64 = 1_766_534_400;
const TEXTS: [&str; 4] =
    ["Hello Bob", "", "One\nTwo\n\n{\"id\":\"no header\"}\n", "Zoë, 今日は 👨‍👩‍👧‍👦 \0"];

#[derive(Default)]
struct Made(Vec<Value>);

impl Made {
    /// Something that has to open to this, here as well.
    fn add(&mut self, name: &str, kind: &str, input: Value, result: Value) {
        if let Some(got) = answer(kind, &Input(&input)) {
            assert_eq!(got, Ok(result.clone()), "{name}");
        }
        self.0.push(json!({ "name": name, "open": kind, "input": input, "result": result }));
    }

    /// A message, whose header has an id we can't know before.
    fn message(&mut self, name: &str, kind: &str, input: Value, text: &str, links: Links) {
        let result = answer(kind, &Input(&input)).unwrap().unwrap();
        assert_eq!(result["text"], text, "{name}");
        assert_eq!(result["sent"]["at"], NOW, "{name}");
        assert_eq!(result["sent"]["replyTo"], json!(links.reply_to), "{name}");
        assert_eq!(result["sent"]["editOf"], json!(links.edit_of), "{name}");
        self.0.push(json!({ "name": name, "open": kind, "input": input, "result": result }));
    }
}

/// `base` with these as well.
fn with(base: &Value, more: Value) -> Value {
    let mut all = base.clone();
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}

/// The private key, as the cases have it.
fn private(who: &Person) -> Value {
    whole(&who.backup)["private"]["encryptionKey"].clone()
}

fn between(me: &Person, them: &Person) -> Value {
    json!({ "mine": private(me), "theirs": them.keys.encryption })
}

fn embeds() -> Vec<Embed> {
    let media = Media { url: "https://example.com/a.png".into(), width: Some(100), height: None };
    let embed = Embed {
        kind: Kind::Article,
        url: "https://example.com/a".into(),
        title: Some("A \"title\"\n今日".into()),
        description: None,
        colour: Some(0xff_88_00),
        site: Some("Example".into()),
        image: None,
        thumbnail: Some(media.clone()),
        video: None,
    };
    let other = Embed {
        kind: Kind::Image,
        url: "https://example.com/b?x=1#y".into(),
        title: None,
        colour: None,
        site: None,
        thumbnail: None,
        image: Some(media),
        ..embed.clone()
    };
    vec![embed, other]
}

fn accounts(made: &mut Made, ann: &Person, bob: &Person) {
    let keys = json!({
        "identityKey": ann.keys.identity,
        "encryptionKey": ann.keys.encryption,
        "encryptionKeySignature": ann.keys.signature,
    });
    made.add("new keys", "encryptionKey.verify", keys, true.into());
    let export_key = encode(&random::<64>());
    let backup = ann.backup.seal(&export_key).unwrap();
    let input = json!({ "exportKey": export_key, "backup": backup });
    made.add("key backup", "keyBackup.open", input, whole(&ann.backup));

    let code = RecoveryCode::new();
    assert_eq!(RecoveryCode::read(&code.shown()).unwrap().plain(), code.plain());
    let input = json!({ "code": *code.shown(), "backup": code.seal(&ann.backup) });
    made.add("recovery backup", "recoveryBackup.open", input, whole(&ann.backup));
    let proof = json!({ "auth": code.proof(), "verifier": code.verifier() });
    made.add("recovery proof", "recoveryCode.auth", json!({ "code": code.plain() }), proof);

    let number = safety_number((ann.id, &ann.keys.identity), (bob.id, &bob.keys.identity)).unwrap();
    let of = |who: &Person| json!({ "id": who.id, "identityKey": who.keys.identity });
    made.add("safety number", "safetyNumber", json!({ "a": of(bob), "b": of(ann) }), number.into());

    let password = "correct horse Zoë 🐴";
    let (setup, record, export_key) = super::opens::sign_up("ann", password);
    let input = json!({
        "serverSetup": setup, "registrationRecord": record, "userIdentifier": "ann", "password": password,
    });
    made.add("new password", "opaque.login", input, json!({ "exportKey": export_key }));
}

fn direct(made: &mut Made, ann: &Person, bob: &Person) {
    let people = (ann.id, bob.id);
    let chat = Conversation::with(&ann.encryption, &bob.keys.encryption).unwrap();
    let from = json!({ "keys": between(bob, ann), "senderId": ann.id, "recipientId": bob.id });
    for (at, text) in TEXTS.into_iter().enumerate() {
        let links = Links { reply_to: (at > 1).then_some(8), edit_of: (at > 2).then_some(9) };
        let input = with(&from, json!({ "envelope": chat.seal(people, text, links, NOW) }));
        made.message(&format!("DM {at}"), "dm.open", input, text, links);
    }
    let own = json!({ "keys": between(ann, ann), "userId": ann.id });
    let notes = Conversation::notes(&ann.encryption).unwrap();
    let envelope = notes.seal((ann.id, ann.id), "Milk", Links::default(), NOW);
    let input = json!({
        "purpose": "notes", "senderId": ann.id, "recipientId": ann.id, "envelope": envelope,
    });
    made.message("note", "dm.open", with(&own, input), "Milk", Links::default());

    let envelope = chat.seal_reaction(99, bob.id, people, "👍").unwrap();
    let input = json!({ "messageId": 99, "reactorId": bob.id, "envelope": envelope });
    made.add("reaction", "reaction.open", with(&from, input), "👍".into());
    for wrong in ["", "a\0b", &"x".repeat(513)] {
        assert_eq!(chat.seal_reaction(99, bob.id, people, wrong), Err(Refused));
    }

    let key = random();
    let envelope = chat.seal_call_key("c0ffee", ann.id, bob.id, &key);
    let input = json!({
        "keys": between(bob, ann), "callId": "c0ffee", "callerId": ann.id, "calleeId": bob.id,
        "envelope": envelope,
    });
    made.add("call key", "callKey.open", input, encode(&key).into());

    let content = chat.seal(people, "links", Links::default(), NOW);
    let envelope = chat.seal_previews(50, people, &content, &embeds()).unwrap();
    let text = "See https://example.com/a and (https://example.com/b?x=1#y).";
    let input = json!({ "messageId": 50, "content": content, "text": text, "envelope": envelope });
    made.add("previews", "dmPreviews.open", with(&from, input), embed_json(&embeds()));

    let keys = OwnKeys::new(&ann.encryption, ann.id).unwrap();
    let words: Vec<String> = ["Voicaw", "naïve", "รัก", "a\"b"].map(String::from).into();
    let envelope = keys.seal_words(&words).unwrap();
    // The nonce, a step's worth, and the tag.
    assert_eq!(decode(&envelope[3..]).unwrap().len(), 12 + 1024 + 16);
    made.add("words", "dictionary.open", with(&own, json!({ "envelope": envelope })), words.into());
    assert_eq!(keys.seal_words(&vec!["x".repeat(1000); 50]), None);

    let count = |id: &str, uses| (id.to_owned(), uses);
    let usage = EmojiUsage {
        counts: [count("smile", 5), count("custom:3", 2)].into(),
        reactions: [count("heart", 1)].into(),
        tone: Some(3),
    };
    let input = json!({ "envelope": keys.seal_emoji(&usage) });
    let result =
        json!({ "counts": by_id(usage.counts), "reactions": by_id(usage.reactions), "tone": 3 });
    made.add("emoji", "emojiUsage.open", with(&own, input), result);
    let many = (0..2000).map(|at| (format!("emoji-number-{at}"), at + 1)).collect();
    let envelope = keys.seal_emoji(&EmojiUsage { counts: many, ..EmojiUsage::default() });
    assert_eq!(decode(&envelope[3..]).unwrap().len(), 12 + 8192 + 16);
    let kept = keys.open_emoji(&envelope).unwrap();
    let is_kept = |id: &str| kept.counts.iter().any(|(one, _)| one == id);
    assert!(is_kept("emoji-number-1999") && !is_kept("emoji-number-0"));
    let input = with(&own, json!({ "envelope": envelope }));
    let result = json!({ "counts": by_id(kept.counts), "reactions": {}, "tone": null });
    made.add("more emoji than fit", "emojiUsage.open", input, result);
}

fn group(made: &mut Made, ann: &Person, bob: &Person) {
    let eve = person(31);
    let mut entries: Vec<(String, String)> = Vec::new();
    let added = |who: &Person| Change::Added { who: who.id, key: who.keys.identity.clone() };
    let changes = [
        (ann, Change::Created { key: ann.keys.identity.clone() }),
        (ann, added(bob)),
        (bob, added(&eve)),
        (ann, Change::Removed { who: eve.id }),
        (ann, Change::Left),
    ];
    let read =
        |entries: &[(String, String)]| {
            let entries = entries.iter().enumerate().map(|(number, (record, signature))| {
                LogEntry { number: number as i64, record, signature }
            });
            Log::check(GROUP, entries)
        };
    for (who, change) in changes {
        let before = read(&entries).unwrap_or_default();
        let record = Record { by: who.id, at: NOW, change };
        entries.push(new_record(GROUP, &before, &record, &who.identity));
        assert_eq!(read(&entries).unwrap().records.last(), Some(&record));
    }
    let entries_json: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(seq, (record, signature))| json!({ "seq": seq, "record": record, "signature": signature }))
        .collect();
    let input = json!({ "groupId": GROUP, "entries": entries_json });
    let log = answer("groupLog.verify", &Input(&input)).unwrap().unwrap();
    assert_eq!(
        (&log["members"], &log["ownerId"]),
        (&json!([[bob.id, bob.keys.identity]]), &Value::Null)
    );
    made.add("group log", "groupLog.verify", input, log);

    let key = random();
    let epoch = EpochKey::new(GROUP, 3, &key);
    let of = json!({ "key": encode(&key), "groupId": GROUP, "epoch": 3 });
    let copy = KeyCopy { group: GROUP, epoch: 3, log_seq: 2, by: ann.id, to: bob.id };
    let input = json!({
        "keys": between(bob, ann), "groupId": GROUP, "epoch": 3, "logSeq": 2, "creatorId": ann.id,
        "memberId": bob.id, "probe": epoch.key.seal_as("v1.", "probe", b"It opens"),
        "envelope": copy.wrap(&key, &ann.encryption, &bob.keys.encryption).unwrap(),
    });
    made.add("group key", "groupKey.unwrap", input, "It opens".into());

    let by_ann = with(&of, json!({ "senderId": ann.id, "identityKey": ann.keys.identity }));
    for (at, text) in TEXTS.into_iter().enumerate() {
        let links = Links { reply_to: (at > 1).then_some(8), edit_of: (at > 2).then_some(9) };
        let input = json!({
            "replyTo": links.reply_to, "editOf": links.edit_of,
            "envelope": epoch.seal_message(ann.id, &ann.identity, text, links, NOW),
        });
        let input = with(&by_ann, input);
        assert_eq!(answer("groupMessage.open", &Input(&input)).unwrap().unwrap()["verified"], true);
        made.message(&format!("group message {at}"), "groupMessage.open", input, text, links);
    }
    let input = json!({
        "messageId": 41, "reactorId": ann.id,
        "envelope": epoch.seal_reaction(41, ann.id, &ann.identity, "🎉").unwrap(),
    });
    let result = json!({ "emoji": "🎉", "signed": true, "verified": true });
    made.add("group reaction", "groupReaction.open", with(&by_ann, input), result);

    let call = random();
    let input = json!({
        "callId": "c0ffee", "callerId": ann.id,
        "envelope": epoch.seal_call_key("c0ffee", ann.id, &ann.identity, &call),
    });
    made.add("group call key", "groupCallKey.open", with(&by_ann, input), encode(&call).into());

    let content = epoch.seal_message(ann.id, &ann.identity, "links", Links::default(), NOW);
    let input = json!({
        "messageId": 60, "content": content, "text": "https://example.com/a https://example.com/b?x=1#y",
        "envelope": epoch.seal_previews(60, ann.id, &ann.identity, &content, &embeds()).unwrap(),
    });
    made.add("group previews", "groupPreviews.open", with(&by_ann, input), embed_json(&embeds()));

    let (picture, data) = Picture::seal(GROUP, b"a picture");
    let json = picture_json(&picture);
    let input = json!({ "groupId": GROUP, "picture": json, "data": data });
    made.add("group picture", "groupPicture.open", input, encode(b"a picture").into());

    let mut name = NewName {
        name: " Zoë's \"🎉\"\n party ",
        picture: Some(&picture),
        version: 2,
        by: bob.id,
        is_first: false,
        is_picture: true,
        at: NOW,
    };
    let signed = SignedName::new(GROUP, &name, &bob.identity).unwrap();
    let identities = json!({ (bob.id.to_string()): bob.keys.identity });
    let named = with(&of, json!({ "identityKeys": identities }));
    let result = json!({
        "name": "Zoë's \"🎉\" party", "version": 2, "renamerId": bob.id, "initial": false, "at": NOW,
        "picture": json, "change": "picture",
    });
    let input = with(&named, json!({ "envelope": epoch.seal_name(&signed) }));
    made.add("group name", "groupName.open", input, result.clone());
    // The next key's maker passes it on as it is.
    let opened = epoch.open_name(&epoch.seal_name(&signed), |_| Some(&bob.keys.identity)).unwrap();
    let next = random();
    let envelope = EpochKey::new(GROUP, 4, &next).seal_name(&opened.signed);
    let input = json!({ "key": encode(&next), "epoch": 4, "envelope": envelope });
    made.add("group name, passed on", "groupName.open", with(&named, input), result);
    let long = "👨‍👩‍👧‍👦".repeat(100);
    (name.name, name.picture) = (&long, None);
    assert!(SignedName::new(GROUP, &name, &bob.identity).is_ok());
}

fn post_quantum(made: &mut Made, ann: &Person, bob: &Person) {
    let (kem, own, signing) = (random::<64>(), random::<32>(), random::<32>());
    let json = json!({
        "v": 1, "kemSeed": encode(&kem), "selfSecret": encode(&own), "sigSeed": encode(&signing),
    });
    let mut keys = whole(&ann.backup);
    keys["private"]["pq"] = json.clone();
    let secrets = PostQuantumSecrets::of(&Backup::from_json(keys.to_string().into()).unwrap())
        .unwrap()
        .unwrap();
    let public = secrets.public().unwrap();
    let input = json!({
        "identityKey": ann.keys.identity, "kemKey": public.kem, "sigKeyHash": public.signing_hash,
        "pqKeysSignature": public.sign(&ann.identity),
    });
    made.add("post-quantum keys", "pqKeys.verify", input, true.into());

    let key = random();
    let context = epoch_context((ann.id, bob.id), 2, bob.id, ann.id);
    let wrapping =
        Wrapping { mine: &bob.encryption, theirs: &ann.keys.encryption, context: &context };
    let input = json!({
        "keys": between(ann, bob), "myEncryptionKey": ann.keys.encryption, "kemSeed": json["kemSeed"],
        "userA": ann.id, "userB": bob.id, "epoch": 2, "creatorId": bob.id, "memberId": ann.id,
        "envelope": wrapping.wrap(&key, &public.kem).unwrap(),
    });
    made.add("hybrid key", "hybridKey.unwrap", input, encode(&key).into());
    let own = secrets.own_key(OwnPurpose::Notes).seal_as("v1.", "probe", b"Only mine");
    let input = json!({
        "selfSecret": json["selfSecret"], "purpose": "voicaw/notes-key/v2", "envelope": own,
    });
    made.add("own key", "selfKey.open", input, "Only mine".into());
}

fn attachments(made: &mut Made) {
    for size in [0, 1, 1000, PIECE, PIECE + 10] {
        let file: Vec<u8> = (0..size).map(|at| (at * 31 + (at >> 8)) as u8).collect();
        let sealer = Sealer::new(size).unwrap();
        let mut stored = Vec::new();
        let mut rest = file.as_slice();
        for piece in 0..sealer.pieces() {
            sealer.seal(piece, &mut rest, &mut stored).unwrap();
        }
        assert_eq!(stored.len() as u64, sealer.stored_size());
        let input = json!({
            "key": sealer.key(), "nonce": sealer.nonce(), "size": size, "data": encode(&stored),
        });
        let hash = encode(&Sha256::digest(&file));
        made.add(&format!("file of {size} bytes"), "attachment.open", input, hash.into());
        let input = json!({ "key": sealer.key(), "data": encode(&sealer.seal_poster(b"small")) });
        made.add("its poster", "attachment.openPoster", input, encode(b"small").into());
    }
    let shorter = Sealer::new(10).unwrap().seal(0, &mut &b"short"[..], &mut Vec::new());
    assert!(shorter.is_err());

    let folder = "https://files.example/uploads/";
    let sealer = Sealer::new(5).unwrap();
    let video = Address {
        url: format!("{folder}a.bin"),
        key: sealer.key(),
        is_plain: false,
        nonce: Some(sealer.nonce()),
        kind: "video/mp4".into(),
        size: Some(5),
        shape: Some((1920, 1080)),
        is_spoiler: true,
        poster: Some(format!("{folder}b_-1.bin")),
        pages: None,
        length: Some(61.3),
        voice: None,
        here: None,
    };
    let voice = Address {
        kind: "audio/ogg".into(),
        shape: None,
        is_spoiler: false,
        poster: None,
        length: Some(3.),
        voice: Some(Some((0..64).collect())),
        here: None,
        ..video.clone()
    };
    let pdf = Address {
        kind: "application/pdf".into(),
        length: None,
        voice: None,
        here: None,
        pages: Some(12),
        ..voice.clone()
    };
    for address in [video, voice, pdf] {
        assert_eq!(Address::read(&address.written()).as_ref(), Some(&address));
        let input = json!({ "url": address.written() });
        made.add(&format!("{address:?}"), "attachment.parseUrl", input, address_json(&address));
    }
}

#[test]
fn makes_what_todays_app_opens() {
    let (ann, bob) = (person(7), person(12));
    let mut made = Made::default();
    accounts(&mut made, &ann, &bob);
    direct(&mut made, &ann, &bob);
    group(&mut made, &ann, &bob);
    post_quantum(&mut made, &ann, &bob);
    attachments(&mut made);
    let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/vectors"));
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("made.json"), json!({ "cases": made.0 }).to_string()).unwrap();
}
