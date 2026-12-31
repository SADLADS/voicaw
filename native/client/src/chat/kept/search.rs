//! Searching a chat, which only its devices can read (Search in encrypted chats in docs/messages.md). Its history is
//! read from the server once, and kept in parts of about 200 messages, each between two ids. Before each search, the server
//! says how many messages each part has now and when one was last edited: it learns nothing of what's looked for.

use std::sync::{Arc, LazyLock};
use std::thread;

use icu_normalizer::DecomposingNormalizerBorrowed;
use redb::{ReadableTable, TableDefinition};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use voicaw_core::search::{Entry, FORWARD, Matcher, Page as Folding, indexed_words, search_has};

use super::super::message::{Body, Row};
use super::super::{Chat, Result, Trouble};
use super::Store;
use crate::device::Device;
use crate::server::{Place, heavy};

/// By chat and its first id: its last id, how many messages the server has of it (some can't be read), and when one
/// was last edited.
const PARTS: TableDefinition<(&str, i64), (i64, u64, i64)> = TableDefinition::new("parts");
const TEXTS: TableDefinition<(&str, i64), &[u8]> = TableDefinition::new("texts");

/// The most the server gives at once.
const PAGE: usize = 100;
const PART: usize = 200;
/// How many parts the server says something of at once.
const RANGES: usize = 2000;
/// Fewer aren't worth another thread.
const PER_THREAD: usize = 32;

/// What's looked for: all of it has to be so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    /// Each may be the start of a word; between quotes, whole words in a row.
    pub words: String,
    /// By any of these.
    pub by: Vec<i64>,
    pub mentions: Vec<i64>,
    /// In any of these, if it's a guild's.
    pub channels: Vec<i64>,
    /// Bits: `voicaw_core::search::LINK` and so on.
    pub has: u32,
    /// In seconds: before this, and not before that.
    pub before: Option<i64>,
    pub after: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: i64,
    pub by: i64,
    pub at: i64,
    pub text: Arc<str>,
    pub is_unsigned: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hits {
    /// Of all there are.
    pub count: usize,
    /// The first of them.
    pub first: Vec<Found>,
}

/// A message as it's kept.
#[derive(Deserialize, Serialize)]
struct Text<'a> {
    id: i64,
    by: i64,
    at: i64,
    has: u32,
    is_unsigned: bool,
    text: &'a str,
    /// As they're compared.
    words: &'a str,
}

/// Letters without marks and case, and everything else as one space: as the page's own (`utils/messageSearch.js`).
struct Fold;

impl Folding for Fold {
    fn fold(&self, text: &str) -> String {
        static MARKS: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\p{M}").expect("it's a pattern"));
        static WORDS: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").expect("it's a pattern"));
        let text = DecomposingNormalizerBorrowed::new_nfkd().normalize(text);
        let text = MARKS.replace_all(&text, "").to_lowercase();
        let mut folded = String::with_capacity(text.len());
        for word in WORDS.find_iter(&text) {
            if !folded.is_empty() {
                folded.push(' ');
            }
            folded.push_str(word.as_str());
        }
        folded
    }
}

struct Looking<'a> {
    wanted: &'a Wanted,
    matcher: Matcher,
}

impl<'a> Looking<'a> {
    fn new(wanted: &'a Wanted) -> Self {
        let mut matcher = Matcher::new(&wanted.words, &Fold);
        for who in &wanted.mentions {
            matcher.mention(&who.to_string());
        }
        matcher.has = wanted.has;
        Self { wanted, matcher }
    }

    fn matches(&self, text: &Text, room: &mut String) -> bool {
        let Wanted { by, before, after, .. } = self.wanted;
        let is_right = (by.is_empty() || by.contains(&text.by))
            && before.is_none_or(|before| text.at < before)
            && after.is_none_or(|after| text.at >= after);
        // (Those two are looked at above, as numbers.)
        let entry =
            Entry { sender: "", time: 0., text: text.text, words: text.words, has: text.has };
        is_right && self.matcher.test(&entry, room)
    }
}

/// The first few of what's found, and how many there are.
#[derive(Default)]
struct Hunt {
    hits: Hits,
    room: String,
}

impl Hunt {
    /// `texts`: the oldest first.
    fn look(&mut self, looking: &Looking, texts: &[Text], limit: usize, newest_first: bool) {
        let mut see = |text: &Text| {
            if looking.matches(text, &mut self.room) {
                self.hits.count += 1;
                if self.hits.first.len() < limit {
                    let Text { id, by, at, is_unsigned, .. } = *text;
                    self.hits.first.push(Found { id, by, at, text: text.text.into(), is_unsigned });
                }
            }
        };
        if newest_first {
            texts.iter().rev().for_each(&mut see);
        } else {
            texts.iter().for_each(&mut see);
        }
    }
}

/// What's said of a part: its first and last id, how many messages the server has of it, and its last edit.
type Known = ((i64, i64), u64, i64);

/// Some of a chat's history, between two ids.
struct Part {
    ids: (i64, i64),
    rows: u64,
    edited: i64,
    /// The oldest first.
    texts: Vec<Owned>,
}

struct Owned {
    id: i64,
    by: i64,
    at: i64,
    has: u32,
    is_unsigned: bool,
    text: Arc<str>,
    words: String,
}

impl Owned {
    fn borrowed(&self) -> Text<'_> {
        let Self { id, by, at, has, is_unsigned, .. } = *self;
        Text { id, by, at, has, is_unsigned, text: &self.text, words: &self.words }
    }
}

fn context(chat: &str, from: i64) -> String {
    format!("voicaw/device-search/v1|{chat}|{from}")
}

pub struct Search {
    store: Store,
    /// So that two searches don't read the same history.
    reading: Mutex<()>,
}

impl Search {
    pub(in crate::chat) fn new(device: &Arc<Device>, place: &Place, me: i64, is_on: bool) -> Self {
        Self { store: Store::new(device, "search", place, me, is_on), reading: Mutex::default() }
    }

    /// Turned off, it's deleted, and every search reads the history again. Waits for the disk.
    pub fn set_on(&self, is_on: bool) -> std::io::Result<()> {
        self.store.set_on(is_on)
    }

    pub fn clear(&self) -> std::io::Result<()> {
        self.store.clear()
    }

    pub fn size(&self) -> u64 {
        self.store.size()
    }

    /// Of each part of a chat, the oldest first.
    fn parts(&self, chat: &str) -> Result<Vec<Known>> {
        let parts = self.store.read(|reading| {
            let table = reading.open_table(PARTS)?;
            let mut parts = Vec::new();
            for part in table.range((chat, 0)..=(chat, i64::MAX))? {
                let (key, value) = part?;
                let (to, rows, edited) = value.value();
                parts.push(((key.value().1, to), rows, edited));
            }
            Ok(parts)
        });
        Ok(parts?.unwrap_or_default())
    }

    /// In place of any that have some of the same ids.
    fn keep(&self, chat: &str, part: &Part) -> Result<()> {
        let (from, to) = part.ids;
        let texts: Vec<_> = part.texts.iter().map(Owned::borrowed).collect();
        let texts = postcard::to_stdvec(&texts).map_err(|_| Trouble::Refused)?;
        let sealed = self.store.device.key().seal(&context(chat, from), &texts);
        self.store.write(|writing| {
            let (mut texts, mut table) = (writing.open_table(TEXTS)?, writing.open_table(PARTS)?);
            let mut replaced = Vec::new();
            for found in table.range((chat, 0)..=(chat, to))?.rev() {
                let (key, value) = found?;
                if value.value().0 < from {
                    break;
                }
                replaced.push(key.value().1);
            }
            for from in replaced {
                texts.remove((chat, from))?;
                table.remove((chat, from))?;
            }
            texts.insert((chat, from), &*sealed)?;
            table.insert((chat, from), (to, part.rows, part.edited))?;
            Ok(())
        })
    }

    fn forget(&self, chat: &str, parts: &[i64]) -> Result<()> {
        self.store.write(|writing| {
            let (mut texts, mut table) = (writing.open_table(TEXTS)?, writing.open_table(PARTS)?);
            for from in parts {
                texts.remove((chat, *from))?;
                table.remove((chat, *from))?;
            }
            Ok(())
        })
    }

    /// Through what's kept, on several threads.
    fn look(&self, chat: &str, wanted: &Wanted, limit: usize, newest_first: bool) -> Result<Hits> {
        let mut parts: Vec<_> = self.parts(chat)?.iter().map(|((from, _), ..)| *from).collect();
        if newest_first {
            parts.reverse();
        }
        let looking = Looking::new(wanted);
        let look = |parts: &[i64]| -> Result<Hits> {
            let mut hunt = Hunt::default();
            self.store.read(|reading| {
                let table = reading.open_table(TEXTS)?;
                for from in parts {
                    let Some(sealed) = table.get((chat, *from))? else { continue };
                    let opened = self
                        .store
                        .device
                        .key()
                        .open(&context(chat, *from), sealed.value().to_vec());
                    // One that's damaged is as if it weren't there.
                    let Ok(opened) = opened else { continue };
                    let Ok(texts) = postcard::from_bytes::<Vec<Text>>(&opened) else { continue };
                    hunt.look(&looking, &texts, limit, newest_first);
                }
                Ok(())
            })?;
            Ok(hunt.hits)
        };
        let threads = thread::available_parallelism().map_or(1, usize::from).min(4);
        let each = parts.len().div_ceil(threads).max(PER_THREAD);
        let found = thread::scope(|scope| {
            let started: Vec<_> =
                parts.chunks(each).map(|parts| scope.spawn(|| look(parts))).collect();
            let join = |thread: thread::ScopedJoinHandle<'_, Result<Hits>>| {
                thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            };
            started.into_iter().map(join).collect::<Result<Vec<_>>>()
        })?;
        let count = found.iter().map(|hits| hits.count).sum();
        let first = found.into_iter().flat_map(|hits| hits.first).take(limit).collect();
        Ok(Hits { count, first })
    }

    /// Brings what's kept of a chat to how it is now: what's new, what's changed, and what was never read.
    async fn read(
        self: &Arc<Self>,
        chat: &Chat,
        progress: &mut (dyn FnMut(usize) + Send),
    ) -> Result<()> {
        let name: Arc<str> = chat.id().into();
        let parts = || {
            let (copy, name) = (self.clone(), name.clone());
            heavy(move || copy.parts(&name))
        };
        let last = |parts: &[Known]| parts.last().map_or(0, |((_, to), ..)| *to);
        let mut read = 0;
        let mut fill = async |low: i64, high: Option<i64>| {
            let mut history = History::new(chat, low, high);
            while let Some(part) = history
                .next(&mut |rows| {
                    read += rows;
                    progress(read);
                })
                .await?
            {
                let (copy, name) = (self.clone(), name.clone());
                heavy(move || copy.keep(&name, &part)).await?;
            }
            Ok::<_, Trouble>(())
        };

        // The newest first: it's what is most likely looked for. A small part at the end is read again with what's
        // new, so that there aren't soon as many of them as searches.
        let mut known = parts().await?;
        known.pop_if(|(_, rows, _)| *rows < PAGE as u64);
        let newest = last(&known);
        fill(newest, None).await?;
        let known = parts().await?;
        let top = last(&known).max(newest);

        let mut old = Vec::new();
        for known in known.chunks(RANGES) {
            let now = chat.counts(known.iter().map(|(ids, ..)| *ids).collect()).await?;
            for (((from, _), rows, edited), now) in known.iter().zip(now) {
                if (now.rows, now.edited) != (*rows, *edited) {
                    old.push(*from);
                }
            }
        }
        if !old.is_empty() {
            let (copy, name) = (self.clone(), name.clone());
            heavy(move || copy.forget(&name, &old)).await?;
        }

        // Those, and where reading was stopped before, up to the first message there is.
        let mut next = top + 1;
        for ((from, to), ..) in parts().await?.into_iter().rev() {
            if to + 1 < next {
                fill(to, Some(next)).await?;
            }
            next = from;
        }
        if next > 1 {
            fill(0, Some(next)).await?;
        }
        Ok(())
    }
}

/// Reads a chat's history from the server, the newest first, in parts that together are all between two ids.
struct History<'a> {
    chat: &'a Chat,
    /// After this one.
    low: i64,
    /// Before this one.
    next: Option<i64>,
    /// The last id of the part that's being gathered. None: up to its newest.
    to: Option<i64>,
    rows: Vec<Row>,
    is_done: bool,
}

impl<'a> History<'a> {
    fn new(chat: &'a Chat, low: i64, high: Option<i64>) -> Self {
        let to = high.map(|high| high - 1);
        Self { chat, low, next: high, to, rows: Vec::new(), is_done: false }
    }

    async fn next(&mut self, progress: &mut (dyn FnMut(usize) + Send)) -> Result<Option<Part>> {
        if self.is_done {
            return Ok(None);
        }
        while !self.is_done && self.rows.len() < PART {
            let mut page = self.chat.rows(self.next, PAGE).await?;
            self.is_done = page.len() < PAGE;
            self.next = page.first().map(|row| row.id).or(self.next);
            let asked = page.len();
            page.retain(|row| row.id > self.low);
            self.is_done |= page.len() < asked;
            progress(page.len());
            page.append(&mut self.rows);
            self.rows = page;
        }
        let rows = std::mem::take(&mut self.rows);
        let to = self.to.or_else(|| rows.last().map(|row| row.id));
        let first = if self.is_done { Some(self.low + 1) } else { rows.first().map(|row| row.id) };
        let Some(ids) = first.zip(to).filter(|(first, to)| first <= to) else { return Ok(None) };
        self.to = Some(ids.0 - 1);
        let count = rows.len() as u64;
        let edited = rows.iter().filter_map(|row| row.edited_at).max().unwrap_or(0);
        let texts = self.chat.texts(rows).await?;
        Ok(Some(Part { ids, rows: count, edited, texts }))
    }
}

impl Chat {
    /// Those that can be read, for searching.
    async fn texts(&self, rows: Vec<Row>) -> Result<Vec<Owned>> {
        let reader = self.reader(rows.iter().map(|row| row.epoch)).await?;
        let open = move |row: Row| {
            let text = reader.text(&row.sealed());
            let Body::Text(content) = text.body else { return None };
            Some(Owned {
                id: row.id,
                by: row.sender_id,
                at: row.timestamp,
                has: search_has(&content),
                is_unsigned: text.is_unsigned,
                words: indexed_words(&content, &Fold),
                text: content,
            })
        };
        let is_message = |row: &Row| row.system.is_none();
        Ok(heavy(move || rows.into_iter().filter(is_message).filter_map(open).collect()).await)
    }

    /// The first `limit` of what's wanted. `progress`: how many messages were read from the server until now, for the
    /// first search of a long chat. Dropped, it stops; the next one goes on from there. `is_more`: only more of the
    /// same, through what's here.
    pub async fn search(
        &self,
        wanted: Wanted,
        limit: usize,
        newest_first: bool,
        is_more: bool,
        mut progress: impl FnMut(usize) + Send,
    ) -> Result<Hits> {
        let search = self.chats.search().clone();
        if !search.store.is_on() {
            return self.search_without(wanted, limit, newest_first, progress).await;
        }
        if !is_more {
            let _alone = search.reading.lock().await;
            match search.read(self, &mut progress).await {
                // Then what's here is what there is.
                Err(Trouble::Server(failure)) if failure.is_unreachable() => {}
                read => read?,
            }
        }
        let name = self.id();
        heavy(move || search.look(&name, &wanted, limit, newest_first)).await
    }

    /// Nothing's kept: all of it is read again.
    async fn search_without(
        &self,
        wanted: Wanted,
        limit: usize,
        newest_first: bool,
        mut progress: impl FnMut(usize) + Send,
    ) -> Result<Hits> {
        let looking = Looking::new(&wanted);
        let mut hits = Hits::default();
        let mut history = History::new(self, 0, None);
        let mut read = 0;
        while let Some(part) = history
            .next(&mut |rows| {
                read += rows;
                progress(read);
            })
            .await?
        {
            let texts: Vec<_> = part.texts.iter().map(Owned::borrowed).collect();
            let mut hunt = Hunt::default();
            hunt.look(&looking, &texts, limit, newest_first);
            hits.count += hunt.hits.count;
            // It's read from the newest on, so older ones go in front if they're wanted first.
            if newest_first {
                hits.first.extend(hunt.hits.first);
            } else {
                hits.first.splice(0..0, hunt.hits.first);
            }
            hits.first.truncate(limit);
        }
        Ok(hits)
    }
}

/// So that `has:` of the box has them all by name.
pub const HAS: [(&str, u32); 7] = {
    use voicaw_core::search::{FILE, IMAGE, LINK, POLL, SOUND, VIDEO};
    [
        ("link", LINK),
        ("file", FILE),
        ("image", IMAGE),
        ("video", VIDEO),
        ("sound", SOUND),
        ("poll", POLL),
        ("forward", FORWARD),
    ]
};

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn owned(id: i64, by: i64, text: &str) -> Owned {
        Owned {
            id,
            by,
            at: id,
            has: search_has(text),
            is_unsigned: false,
            words: indexed_words(text, &Fold),
            text: text.into(),
        }
    }

    #[test]
    fn finds_what_todays_app_finds() {
        // Made by vectors/search.mjs.
        let recorded = include_str!("../../../../vectors/data/search.json");
        let recorded: Value = serde_json::from_str(recorded).unwrap();
        let entries = recorded["entries"].as_array().unwrap().iter().map(|entry| {
            let owned = owned(
                entry["i"].as_i64().unwrap(),
                entry["s"].as_i64().unwrap(),
                entry["p"].as_str().unwrap(),
            );
            assert_eq!(
                (&*owned.words, owned.has),
                (entry["n"].as_str().unwrap(), entry["h"].as_u64().unwrap() as u32)
            );
            owned
        });
        let entries: Vec<_> = entries.collect();
        let texts: Vec<_> = entries.iter().map(Owned::borrowed).collect();
        let ids = |value: &Value| -> Vec<i64> {
            value.as_array().into_iter().flatten().map(|id| id.as_i64().unwrap()).collect()
        };
        let cases = recorded["cases"].as_array().unwrap();
        assert!(cases.len() > 40);
        for case in cases {
            let params = &case["params"];
            let wanted = Wanted {
                words: params["content"].as_str().unwrap_or_default().into(),
                by: ids(&params["author_id"]),
                mentions: ids(&params["mentions"]),
                channels: vec![],
                has: params["has"].as_u64().unwrap() as u32,
                before: params["before_time"].as_i64(),
                after: params["after_time"].as_i64(),
            };
            let mut hunt = Hunt::default();
            hunt.look(&Looking::new(&wanted), &texts, usize::MAX, false);
            let found: Vec<_> = hunt.hits.first.iter().map(|found| found.id).collect();
            assert_eq!(found, ids(&case["found"]), "{params}");
        }
    }

    /// `cargo test --release -p voicaw-client how_long -- --ignored --nocapture`; `compare/search.mjs` is today's app's.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "it measures"]
    #[expect(clippy::print_stderr)]
    fn how_long_a_long_history_takes() {
        use std::time::Instant;

        let folder = std::env::temp_dir().join(format!("voicaw-search-{}", std::process::id()));
        let device = Arc::new(Device::open(&folder, &crate::device::Keyring::None).unwrap());
        let search = Search::new(&device, &Place::ours(), 1, true);
        let texts = include_str!("../../../../../docs/decisions.md");
        let lines: Vec<_> = texts.lines().filter(|line| line.len() > 20).collect();
        let since = Instant::now();
        for part in 0..500 {
            let ids = (part * 200 + 1, part * 200 + 200);
            let texts =
                (ids.0..=ids.1).map(|id| owned(id, id % 2, lines[id as usize % lines.len()]));
            search.keep("5", &Part { ids, rows: 200, edited: 0, texts: texts.collect() }).unwrap();
        }
        eprintln!("100,000 messages kept in {:?}, {} MB", since.elapsed(), search.size() >> 20);
        for words in ["e", "encrypted ser", "\"never a word\""] {
            let wanted = Wanted { words: words.into(), ..Wanted::default() };
            let since = Instant::now();
            let hits = search.look("5", &wanted, 25, true).unwrap();
            eprintln!("{words}: {} found in {:?}", hits.count, since.elapsed());
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
