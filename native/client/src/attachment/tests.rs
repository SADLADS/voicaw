use std::cell::RefCell;
use std::fs;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};

use data_encoding::BASE64;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::reader::KEPT;
use super::*;

/// Made by vectors/crypto.mjs: today's files, and what today's app makes of them.
const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/data/");

fn stored(input: &Value) -> Vec<u8> {
    match input["file"].as_str() {
        Some(file) => fs::read(format!("{DATA}{file}")).unwrap(),
        None => BASE64.decode(input["data"].as_str().unwrap().as_bytes()).unwrap(),
    }
}

fn opener(input: &Value) -> Opener {
    let text = |name: &str| input[name].as_str().unwrap();
    Opener::new(text("key"), text("nonce"), input["size"].as_u64().unwrap()).unwrap()
}

/// What this side answers to one of the cases, as today's app would.
fn answer(case: &Value) -> Result<Value, io::Error> {
    let input = &case["input"];
    let (opener, stored) = (opener(input), stored(input));
    let hash = |bytes: &[u8]| Value::from(BASE64.encode(&Sha256::digest(bytes)));
    if case["open"] == "attachment.open" {
        // All of the pieces, whether or not anything's in them.
        let whole = opener.stored(&(0..=opener.pieces() - 1));
        if whole != (0..=stored.len() as u64 - 1) {
            return Err(io::Error::other("another size"));
        }
        let mut bytes = Vec::new();
        for (piece, stored) in stored.chunks((PIECE + TAG) as usize).enumerate() {
            let mut stored = stored.to_vec();
            opener.open(piece as u64, &mut stored).map_err(io::Error::other)?;
            bytes.extend(stored);
        }
        return Ok(hash(&bytes));
    }
    let (start, end) = (input["start"].as_u64().unwrap(), input["end"].as_u64().unwrap());
    let (first, last) = (start / PIECE, end / PIECE);
    let range = opener.stored(&(first..=last));
    let mut bytes = Vec::new();
    let mut reader = Reader::new(opener, |range: RangeInclusive<u64>| slice(&stored, range));
    reader.seek(SeekFrom::Start(first * PIECE))?;
    reader.take((last - first + 1) * PIECE).read_to_end(&mut bytes)?;
    Ok(json!({
        "range": { "first": first, "last": last, "from": range.start(), "to": range.end() },
        "sha256": hash(&bytes),
    }))
}

fn slice(stored: &[u8], range: RangeInclusive<u64>) -> io::Result<Vec<u8>> {
    Ok(stored[*range.start() as usize..=*range.end() as usize].to_vec())
}

fn cases() -> Vec<Value> {
    let all: Value =
        serde_json::from_slice(&fs::read(format!("{DATA}crypto.json")).unwrap()).unwrap();
    let ours = ["attachment.open", "attachment.openRange"].map(Value::from);
    all["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|case| ours.contains(&case["open"]))
        .cloned()
        .collect()
}

#[test]
fn opens_what_todays_does_and_refuses_the_rest() {
    let cases = cases();
    assert!(cases.len() > 12);
    for case in cases {
        match answer(&case) {
            Ok(answer) => assert_eq!(answer, case["result"], "{}", case["name"]),
            Err(error) => assert_eq!(case["refused"], true, "{}: {error}", case["name"]),
        }
    }
}

/// A file in memory, encrypted as today's are, and which of its bytes were asked for.
struct Stored {
    bytes: Vec<u8>,
    asked: RefCell<Vec<RangeInclusive<u64>>>,
}

const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
const NONCE: &str = "AAECAwQFBgcICQoL";

fn plain(size: u64) -> Vec<u8> {
    (0..size).map(|i| (i % 251) as u8).collect()
}

impl Stored {
    fn new(size: u64) -> Self {
        let opener = Opener::new(KEY, NONCE, size).unwrap();
        let mut bytes = Vec::new();
        for (piece, text) in plain(size).chunks(PIECE as usize).enumerate() {
            let mut nonce = opener.0.nonce;
            nonce[11] ^= piece as u8;
            let last = u8::from(piece as u64 == opener.pieces() - 1);
            let context = [&CONTEXT[..], &[0, 0, 0, piece as u8, last]].concat();
            let mut text = text.to_vec();
            let tag = opener
                .0
                .cipher
                .encrypt_inout_detached(&Nonce::from(nonce), &context, text.as_mut_slice().into())
                .unwrap();
            bytes.extend(text);
            bytes.extend(tag);
        }
        Self { bytes, asked: RefCell::default() }
    }

    fn reader(&self, size: u64) -> Reader<impl Fetch + '_> {
        Reader::new(Opener::new(KEY, NONCE, size).unwrap(), |range: RangeInclusive<u64>| {
            self.asked.borrow_mut().push(range.clone());
            slice(&self.bytes, range)
        })
    }

    /// The pieces asked for since the last time, as first and last.
    fn asked(&self) -> Vec<(u64, u64)> {
        let piece = |at: &u64| at / (PIECE + TAG);
        self.asked.take().iter().map(|range| (piece(range.start()), piece(range.end()))).collect()
    }
}

#[test]
fn downloads_only_what_is_read() {
    let size = 40 * PIECE + 5;
    let file = Stored::new(size);
    let mut reader = file.reader(size);
    let mut bytes = vec![0; 3 * PIECE as usize];
    reader.read_exact(&mut bytes[..10]).unwrap();
    assert_eq!(file.asked(), [(0, 1)], "a quick start");
    reader.seek(SeekFrom::End(-5)).unwrap();
    reader.read_exact(&mut bytes[..5]).unwrap();
    assert_eq!(bytes[..5], plain(size)[size as usize - 5..]);
    assert_eq!(file.asked(), [(40, 40)], "the index at the end, and nothing on the way");
    reader.seek(SeekFrom::Start(3)).unwrap();
    reader.read_exact(&mut bytes).unwrap();
    assert_eq!(bytes, plain(size)[3..][..bytes.len()]);
    assert_eq!(file.asked(), [(2, 3)], "what's here isn't downloaded again");
    reader.read_exact(&mut bytes).unwrap();
    assert_eq!(file.asked(), [(4, 7)], "more at once as it goes on");
    reader.seek(SeekFrom::Start(39 * PIECE)).unwrap();
    reader.read_exact(&mut bytes[..1]).unwrap();
    assert_eq!(file.asked(), [(39, 39)], "a jump, up to what's here");
}

#[test]
fn reads_all_of_it_in_little_memory() {
    let size = 60 * PIECE + 1;
    let file = Stored::new(size);
    let mut reader = file.reader(size);
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).unwrap();
    assert!(bytes == plain(size));
    assert_eq!(reader.kept.len(), KEPT);
    let last = file.asked().last().copied();
    assert_eq!(last, Some((54, 60)));
}

#[test]
fn damage_and_trouble_on_the_way_differ() {
    let size = 3 * PIECE;
    let mut file = Stored::new(size);
    file.bytes[(PIECE + TAG) as usize + 7] ^= 1;
    let mut byte = [0];
    let mut reader = file.reader(size);
    let error = reader.read(&mut byte).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.get_ref().unwrap().is::<Error>());
    assert!(reader.kept.is_empty());
    // The rest of it can still be read.
    reader.seek(SeekFrom::Start(2 * PIECE)).unwrap();
    assert_eq!(reader.read(&mut byte).unwrap(), 1);

    let mut file = Stored::new(size);
    let stored = (PIECE + TAG) as usize;
    file.bytes[..2 * stored].rotate_left(stored);
    let error = file.reader(size).read(&mut byte).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData, "two pieces the other way round");

    let file = Stored::new(size);
    let mut offline = true;
    let mut reader =
        Reader::new(Opener::new(KEY, NONCE, size).unwrap(), |range: RangeInclusive<u64>| {
            if std::mem::take(&mut offline) {
                return Err(ErrorKind::ConnectionReset.into());
            }
            slice(&file.bytes, range)
        });
    assert_eq!(reader.read(&mut byte).unwrap_err().kind(), ErrorKind::ConnectionReset);
    assert_eq!(reader.read(&mut byte).unwrap(), 1, "tried again");
}

#[test]
fn refuses_addresses_that_cannot_be_right() {
    let huge = PIECE * u64::from(u32::MAX) + 1;
    for (key, nonce, size) in [
        ("", NONCE, 1),
        (&KEY[1..], NONCE, 1),
        ("not base64!", NONCE, 1),
        (KEY, "AAEC", 1),
        (KEY, NONCE, huge),
    ] {
        assert_eq!(Opener::new(key, nonce, size).err(), Some(Error::Address));
    }
}

#[test]
fn the_uploads_a_message_names() {
    let one = "![a \\[1\\].png](https://s3.test/uploads/a.bin#v=1&k=K&t=image%2Fpng&s=1)";
    let video = "![v](https://s3.test/uploads/v.bin#v=2&k=K&n=AAAAAAAAAAAAAAAA&t=video%2Fmp4&s=9&p=poster.bin)";
    let others =
        "![gif](https://e.com/cat.gif) ![draft](attachment:3) https://s3.test/uploads/plain.bin";
    let text = format!("fwd:v1:{{}}\n{one} {video}{one} {others}");
    assert_eq!(uploads_in(&text), ["a.bin", "v.bin", "poster.bin"]);
    assert!(uploads_in("").is_empty());
}
