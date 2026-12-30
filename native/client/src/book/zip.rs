//! A `.zip` read in place (`client/src/utils/zip.js`): its directory from its end, and each file in it only once it's asked
//! for, so a big one is never in memory whole. Encrypted files, and any that are packed in a way of their own, are left out.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};

use flate2::read::DeflateDecoder;
use percent_encoding::percent_decode_str;

const END: u32 = 0x0605_4b50;
/// Of those over 4 GB.
const END_64_PLACE: u32 = 0x0706_4b50;
const END_64: u32 = 0x0606_4b50;
const LISTED: u32 = 0x0201_4b50;
const FILE: u32 = 0x0403_4b50;
/// The end with the longest remark there may be after it.
const LONGEST_END: u64 = 65_557;
/// A directory of far more files than anybody asks for.
const MOST_LISTED: u64 = 64 * 1024 * 1024;

fn broken() -> io::Error {
    ErrorKind::InvalidData.into()
}

/// Numbers in a part of the file, the smallest byte first.
struct Numbers(Vec<u8>);

impl Numbers {
    fn read<const LENGTH: usize>(&self, at: usize) -> io::Result<[u8; LENGTH]> {
        let bytes = self.0.get(at..).and_then(|rest| rest.first_chunk());
        bytes.copied().ok_or_else(broken)
    }

    fn two(&self, at: usize) -> io::Result<u16> {
        self.read(at).map(u16::from_le_bytes)
    }

    fn four(&self, at: usize) -> io::Result<u32> {
        self.read(at).map(u32::from_le_bytes)
    }

    fn eight(&self, at: usize) -> io::Result<u64> {
        self.read(at).map(u64::from_le_bytes)
    }
}

struct Entry {
    is_packed: bool,
    /// As it's stored.
    length: u64,
    pub size: u64,
    at: u64,
}

pub struct Zip<File> {
    file: File,
    entries: HashMap<String, Entry>,
    /// What each is called in small letters.
    small: HashMap<String, String>,
}

/// With what's written as `%20` decoded, or as it is if any of that's wrong.
pub fn decoded(text: &str) -> Cow<'_, str> {
    let is_encoded = text.split('%').skip(1).all(|rest| {
        rest.as_bytes().first_chunk::<2>().is_some_and(|it| it.iter().all(u8::is_ascii_hexdigit))
    });
    let decoded = percent_decode_str(text).decode_utf8().ok().filter(|_| is_encoded);
    decoded.unwrap_or(Cow::Borrowed(text))
}

/// A path as zips and the files in them write it: without "." or "..", and what's written as `%20` decoded.
pub fn plain_path(path: &str) -> String {
    let path = path.replace('\\', "/");
    let decoded = decoded(&path);
    let mut parts = Vec::new();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    parts.join("/")
}

impl<File: Read + Seek> Zip<File> {
    /// `most`: one with more files than that isn't opened.
    pub fn open(mut file: File, most: u64) -> io::Result<Self> {
        let size = file.seek(SeekFrom::End(0))?;
        let mut part = |from: u64, length: u64| {
            file.seek(SeekFrom::Start(from))?;
            let mut bytes = Vec::new();
            file.by_ref().take(length).read_to_end(&mut bytes)?;
            Ok::<_, io::Error>(Numbers(bytes))
        };
        let tail = part(size.saturating_sub(LONGEST_END), LONGEST_END)?;
        let last = tail.0.len().checked_sub(22).ok_or_else(broken)?;
        let is_end = |at: &usize| tail.four(*at).is_ok_and(|it| it == END);
        let end = (0..=last).rev().find(is_end).ok_or_else(broken)?;
        let mut count = u64::from(tail.two(end + 10)?);
        let mut listed = (u64::from(tail.four(end + 16)?), u64::from(tail.four(end + 12)?));
        let place =
            end.checked_sub(20).filter(|at| tail.four(*at).is_ok_and(|it| it == END_64_PLACE));
        if let Some(place) = place {
            let end = part(tail.eight(place + 8)?, 56)?;
            if end.four(0)? == END_64 {
                count = end.eight(32)?;
                listed = (end.eight(48)?, end.eight(40)?);
            }
        }
        if count > most {
            return Err(broken());
        }
        let list = part(listed.0, listed.1.min(MOST_LISTED))?;
        let mut zip = Self { file, entries: HashMap::new(), small: HashMap::new() };
        zip.read(&list, count)?;
        Ok(zip)
    }

    fn read(&mut self, list: &Numbers, count: u64) -> io::Result<()> {
        let mut at = 0;
        for _ in 0..count {
            if at + 46 > list.0.len() || list.four(at)? != LISTED {
                break;
            }
            let (flags, method) = (list.two(at + 8)?, list.two(at + 10)?);
            let mut length = u64::from(list.four(at + 20)?);
            let mut size = u64::from(list.four(at + 24)?);
            let mut place = u64::from(list.four(at + 42)?);
            let long = |part| list.two(at + part).map(usize::from);
            let (name, more, remark) = (long(28)?, long(30)?, long(32)?);
            let mut extra = at + 46 + name;
            let end = extra + more;
            let name = list.0.get(at + 46..extra).ok_or_else(broken)?;
            let name = String::from_utf8_lossy(name);
            // What didn't fit in 32 bits, in this order.
            while extra + 4 <= end {
                let (kind, long) = (list.two(extra)?, list.two(extra + 2)?);
                if kind == 1 {
                    let mut next = extra + 4;
                    for number in [&mut size, &mut length, &mut place] {
                        if *number == u64::from(u32::MAX) {
                            *number = list.eight(next)?;
                            next += 8;
                        }
                    }
                }
                extra += 4 + usize::from(long);
            }
            at = end + remark;
            let is_encrypted = flags & 1 != 0;
            if name.ends_with('/') || is_encrypted || !matches!(method, 0 | 8) {
                continue;
            }
            let path = plain_path(&name);
            self.small.insert(path.to_lowercase(), path.clone());
            self.entries.insert(path, Entry { is_packed: method == 8, length, size, at: place });
        }
        Ok(())
    }

    /// Its path as it's written there: books aren't exact about small and capital letters.
    pub fn find(&self, path: &str) -> Option<&str> {
        if let Some((path, _)) = self.entries.get_key_value(path) {
            return Some(path);
        }
        self.small.get(&path.to_lowercase()).map(String::as_str)
    }

    /// All of one. An error if it's larger than `most`, or than it said: then it's broken, or meant to fill the memory.
    pub fn file(&mut self, path: &str, most: u64) -> io::Result<Vec<u8>> {
        let path = self.find(path).ok_or(ErrorKind::NotFound)?;
        let entry = &self.entries[path];
        if entry.size > most || (!entry.is_packed && entry.length > entry.size) {
            return Err(broken());
        }
        self.file.seek(SeekFrom::Start(entry.at))?;
        let mut head = vec![0; 30];
        self.file.read_exact(&mut head)?;
        let head = Numbers(head);
        if head.four(0)? != FILE {
            return Err(broken());
        }
        let skip = i64::from(head.two(26)?) + i64::from(head.two(28)?);
        self.file.seek(SeekFrom::Current(skip))?;
        let stored = self.file.by_ref().take(entry.length);
        let mut all = Vec::new();
        if entry.is_packed {
            DeflateDecoder::new(stored).take(entry.size + 1).read_to_end(&mut all)?;
        } else {
            stored.take(entry.size + 1).read_to_end(&mut all)?;
        }
        if all.len() as u64 > entry.size { Err(broken()) } else { Ok(all) }
    }
}
