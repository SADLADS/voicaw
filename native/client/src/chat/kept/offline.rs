//! What this device has shown of its chats, to read them without a connection (Offline copy in docs/messages.md), and the
//! lists they're found in.

use std::collections::HashMap;
use std::sync::Arc;

use redb::{ReadableTable, TableDefinition};
use serde::de::DeserializeOwned;

use super::super::message::Message;
use super::super::{Chat, Page, Result};
use super::Store;
use crate::device::Device;
use crate::server::Place;

/// By chat and id: when it was last edited, and the message.
const MESSAGES: TableDefinition<(&str, i64), (i64, &[u8])> = TableDefinition::new("messages");
/// The ids between which nothing of a chat is missing, the oldest first. Ids are shared by all chats: only where these
/// touch is it sure that there's nothing in between.
const RUNS: TableDefinition<&str, Vec<(i64, i64)>> = TableDefinition::new("runs");
const LISTS: TableDefinition<&str, &[u8]> = TableDefinition::new("lists");

/// How many messages at a time are compared with the server's.
const CHECKED: usize = 200;
/// How many of those in one question.
const RANGES: usize = 500;

pub struct Offline(Store);

fn context(chat: &str, id: i64) -> String {
    format!("voicaw/device-message/v1|{chat}|{id}")
}

fn list_context(list: &str) -> String {
    format!("voicaw/device-list/v1|{list}")
}

/// Takes out what's between two ids.
fn without(runs: &mut Vec<(i64, i64)>, (from, to): (i64, i64)) {
    let cut = |(first, last): (i64, i64)| {
        if to < first || from > last {
            return [Some((first, last)), None];
        }
        [(first < from).then(|| (first, from - 1)), (to < last).then(|| (to + 1, last))]
    };
    *runs = runs.iter().copied().flat_map(cut).flatten().collect();
}

impl Offline {
    pub(in crate::chat) fn new(device: &Arc<Device>, place: &Place, me: i64, is_on: bool) -> Self {
        Self(Store::new(device, "offline", place, me, is_on))
    }

    /// Turned off, it's deleted. Waits for the disk.
    pub fn set_on(&self, is_on: bool) -> std::io::Result<()> {
        self.0.set_on(is_on)
    }

    pub fn clear(&self) -> std::io::Result<()> {
        self.0.clear()
    }

    pub fn size(&self) -> u64 {
        self.0.size()
    }

    /// As the server gave it.
    pub(in crate::chat) fn keep_list(&self, name: &str, json: &[u8]) -> Result<()> {
        if !self.0.is_on() {
            return Ok(());
        }
        let sealed = self.0.device.key().seal(&list_context(name), json);
        self.0.write(|writing| {
            writing.open_table(LISTS)?.insert(name, &*sealed)?;
            Ok(())
        })
    }

    pub(in crate::chat) fn list<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let sealed = self.0.read(|reading| {
            Ok(reading.open_table(LISTS)?.get(name)?.map(|sealed| sealed.value().to_vec()))
        });
        let Some(sealed) = sealed?.flatten() else { return Ok(None) };
        let json = self.0.device.key().open(&list_context(name), sealed);
        // One that doesn't open is as good as none.
        Ok(json.ok().and_then(|json| serde_json::from_slice(&json).ok()))
    }

    /// The newest messages that are kept, or those before one. None if nothing of the chat is.
    pub(in crate::chat) fn page(
        &self,
        chat: &str,
        before: Option<i64>,
        limit: usize,
    ) -> Result<Option<Page>> {
        let read = self.0.read(|reading| {
            // Only from the last run: a gap is never passed over without saying so.
            let runs = reading.open_table(RUNS)?.get(chat)?.map(|runs| runs.value());
            let Some(&(from, to)) = runs.as_deref().and_then(|runs| runs.last()) else {
                return Ok(None);
            };
            let to = before.map_or(to, |before| to.min(before - 1));
            let mut sealed = Vec::new();
            if from <= to {
                let messages = reading.open_table(MESSAGES)?;
                for found in messages.range((chat, from)..=(chat, to))?.rev().take(limit + 1) {
                    let (key, value) = found?;
                    sealed.push((key.value().1, value.value().1.to_vec()));
                }
            }
            Ok(Some(sealed))
        });
        let Some(mut sealed) = read?.flatten() else { return Ok(None) };
        let has_more = sealed.len() > limit;
        sealed.truncate(limit);
        let open = |(id, sealed)| -> Option<Message> {
            let json = self.0.device.key().open(&context(chat, id), sealed).ok()?;
            serde_json::from_slice(&json).ok()
        };
        let messages = sealed.into_iter().rev().filter_map(open).collect();
        Ok(Some(Page { messages, has_more, is_kept: true }))
    }

    fn save(
        &self,
        chat: &str,
        messages: &[Arc<Message>],
        is_all: bool,
        saved: &HashMap<i64, Arc<Message>>,
    ) -> Result<HashMap<i64, Arc<Message>>> {
        let stored = messages.iter().filter_map(|message| Some((message.id.stored()?, message)));
        let stored: HashMap<_, _> = stored.map(|(id, message)| (id, message.clone())).collect();
        let to = stored.keys().max().copied().unwrap_or(0);
        let from = if is_all { Some(0) } else { stored.keys().min().copied() };
        let Some(from) = from else { return Ok(stored) };
        let is_new = |(id, message): &(&i64, &Arc<Message>)| {
            saved.get(id).is_none_or(|saved| !Arc::ptr_eq(saved, message))
        };
        let mut sealed = Vec::new();
        for (id, message) in stored.iter().filter(is_new) {
            let json = serde_json::to_vec(&**message).map_err(std::io::Error::from);
            let json = json.map_err(crate::device::Trouble::from)?;
            let edited = message.edited_at.unwrap_or(0);
            sealed.push((*id, edited, self.0.device.key().seal(&context(chat, *id), &json)));
        }
        self.0.write(|writing| {
            let mut kept = writing.open_table(MESSAGES)?;
            // What isn't there any more was deleted.
            kept.retain_in((chat, from)..=(chat, i64::MAX), |(_, id), _| stored.contains_key(&id))?;
            for (id, edited, sealed) in &sealed {
                kept.insert((chat, *id), (*edited, &**sealed))?;
            }
            let mut table = writing.open_table(RUNS)?;
            let mut runs = table.get(chat)?.map(|runs| runs.value()).unwrap_or_default();
            runs.retain(|(first, _)| *first < from);
            // One that this one reaches goes on in it.
            let first = runs.pop_if(|(_, last)| *last >= from - 1).map_or(from, |(first, _)| first);
            if to >= from {
                runs.push((first, to));
            }
            table.insert(chat, runs)?;
            Ok(())
        })?;
        Ok(stored)
    }

    /// Compares what's kept from before an id with what the server has now, and lets go of what was edited or deleted.
    async fn check(self: &Arc<Self>, chat: &Chat, below: i64) -> Result<()> {
        struct Part {
            ids: (i64, i64),
            rows: u64,
            edited: i64,
        }
        let (copy, name) = (self.clone(), chat.id());
        let find = move || {
            copy.0.read(|reading| {
                let runs = reading.open_table(RUNS)?.get(&*name)?.map(|runs| runs.value());
                let messages = reading.open_table(MESSAGES)?;
                let mut parts = Vec::new();
                for (from, to) in runs.unwrap_or_default() {
                    let to = to.min(below - 1);
                    if from > to {
                        continue;
                    }
                    let mut next = from;
                    let mut part = Part { ids: (from, to), rows: 0, edited: 0 };
                    for found in messages.range((&*name, from)..=(&*name, to))? {
                        let (key, value) = found?;
                        part.rows += 1;
                        part.edited = part.edited.max(value.value().0);
                        if part.rows as usize == CHECKED {
                            part.ids = (next, key.value().1);
                            next = key.value().1 + 1;
                            parts.push(std::mem::replace(
                                &mut part,
                                Part { ids: (next, to), rows: 0, edited: 0 },
                            ));
                        }
                    }
                    if next <= to {
                        parts.push(part);
                    }
                }
                Ok(parts)
            })
        };
        let parts = crate::server::heavy(find).await?.unwrap_or_default();
        let mut old = Vec::new();
        for parts in parts.chunks(RANGES) {
            let now = chat.counts(parts.iter().map(|part| part.ids).collect()).await?;
            let is_old = |(part, now): &(&Part, super::super::conversation::Count)| {
                now.rows != part.rows || now.edited > part.edited
            };
            old.extend(parts.iter().zip(now).filter(is_old).map(|(part, _)| part.ids));
        }
        if old.is_empty() {
            return Ok(());
        }
        let (copy, name) = (self.clone(), chat.id());
        let forget = move || {
            copy.0.write(|writing| {
                let mut messages = writing.open_table(MESSAGES)?;
                let mut table = writing.open_table(RUNS)?;
                let mut runs = table.get(&*name)?.map(|runs| runs.value()).unwrap_or_default();
                for (from, to) in old {
                    messages.retain_in((&*name, from)..=(&*name, to), |_, _| false)?;
                    without(&mut runs, (from, to));
                }
                table.insert(&*name, runs)?;
                Ok(())
            })
        };
        crate::server::heavy(forget).await
    }
}

/// Keeps the copy of an open chat as what's shown of it.
pub struct Following {
    copy: Arc<Offline>,
    chat: Chat,
    saved: Arc<HashMap<i64, Arc<Message>>>,
    is_checked: bool,
}

impl Following {
    pub(in crate::chat) fn new(copy: Arc<Offline>, chat: Chat) -> Self {
        Self { copy, chat, saved: Arc::default(), is_checked: false }
    }

    /// `messages`: all that are here, from the server, to the newest. `is_all`: there are none before them. At once when a
    /// chat's opened, then when it's been quiet for half a second.
    pub async fn save(&mut self, messages: Vec<Arc<Message>>, is_all: bool) -> Result<()> {
        if !self.copy.0.is_on() {
            self.saved = Arc::default();
            return Ok(());
        }
        let oldest = messages.iter().find_map(|message| message.id.stored());
        let (copy, chat, saved) = (self.copy.clone(), self.chat.id(), self.saved.clone());
        let save = move || copy.save(&chat, &messages, is_all, &saved);
        self.saved = Arc::new(crate::server::heavy(save).await?);
        if let Some(oldest) = oldest.filter(|_| !self.is_checked) {
            self.is_checked = true;
            self.copy.check(&self.chat, oldest).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_are_cut() {
        let cut = |ids| {
            let mut runs = vec![(0, 10), (20, 30)];
            without(&mut runs, ids);
            runs
        };
        assert_eq!(cut((12, 15)), [(0, 10), (20, 30)]);
        assert_eq!(cut((3, 5)), [(0, 2), (6, 10), (20, 30)]);
        assert_eq!(cut((0, 5)), [(6, 10), (20, 30)]);
        assert_eq!(cut((8, 25)), [(0, 7), (26, 30)]);
        assert_eq!(cut((0, 30)), []);
    }
}
