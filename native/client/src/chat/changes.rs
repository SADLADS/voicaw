//! Who came to a group and who left, between its messages (`useGroupConversation.js`).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::message::{Body, Id, Message};
use crate::encryption::{Change as GroupChange, Record};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum Members {
    Created,
    Added(i64),
    Removed(i64),
    Left,
}

/// From when `me` was first in it.
pub fn changes(records: &[Record], me: i64) -> Vec<Arc<Message>> {
    let is_first = |record: &Record| match &record.change {
        GroupChange::Created { .. } => record.by == me,
        GroupChange::Added { who, .. } => *who == me,
        _ => false,
    };
    let first = records.iter().position(is_first).unwrap_or(0);
    let row = |(at, record): (usize, &Record)| {
        let members = match &record.change {
            GroupChange::Created { .. } => Members::Created,
            GroupChange::Added { who, .. } => Members::Added(*who),
            GroupChange::Removed { who } => Members::Removed(*who),
            GroupChange::Left => Members::Left,
        };
        Arc::new(Message::notice(Id::Change(at), record.by, record.at, Body::Members(members)))
    };
    records.iter().enumerate().skip(first).map(row).collect()
}

/// `changes` where they belong by their time. Those from before the first message wait until nothing older `has_more`.
pub fn with_changes(
    messages: &[Arc<Message>],
    changes: &[Arc<Message>],
    has_more: bool,
) -> Vec<Arc<Message>> {
    let oldest = messages.iter().find(|one| one.id.stored().is_some()).map_or(0, |one| one.at);
    let is_due = |one: &&Arc<Message>| !has_more || one.at >= oldest;
    let mut changes = changes.iter().filter(is_due).cloned().peekable();
    let mut all = Vec::with_capacity(messages.len());
    for message in messages {
        while let Some(change) = changes.next_if(|change| change.at <= message.at) {
            all.push(change);
        }
        all.push(message.clone());
    }
    all.extend(changes);
    all
}

/// Likewise, for what bots said to them alone: after all from the same second.
pub fn with_private(messages: &[Arc<Message>], private: &[Arc<Message>]) -> Vec<Arc<Message>> {
    let mut private = private.iter().cloned().peekable();
    let mut all = Vec::with_capacity(messages.len());
    for message in messages {
        while let Some(one) = private.next_if(|one| one.at < message.at) {
            all.push(one);
        }
        all.push(message.clone());
    }
    all.extend(private);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_between_the_messages() {
        let key = String::new;
        let record = |by, at, change| Record { by, at, change };
        let records = [
            record(1, 10, GroupChange::Created { key: key() }),
            record(1, 10, GroupChange::Added { who: 2, key: key() }),
            record(1, 20, GroupChange::Added { who: 3, key: key() }),
            record(2, 30, GroupChange::Left),
            record(1, 50, GroupChange::Removed { who: 3 }),
        ];
        let message = |id, at| Arc::new(Message::notice(Id::Stored(id), 1, at, Body::Pinned));
        let messages = [message(1, 20), message(2, 40)];
        let ids = |me, has_more| -> Vec<Id> {
            let all = with_changes(&messages, &changes(&records, me), has_more);
            all.iter().map(|one| one.id.clone()).collect()
        };
        let (stored, change) = (Id::Stored, Id::Change);
        let all = [change(0), change(1), change(2), stored(1), change(3), stored(2), change(4)];
        assert_eq!(ids(1, false), all);
        // Nobody sees what was before them.
        assert_eq!(ids(3, false), all[2..]);
        assert_eq!(ids(1, true), all[2..]);
        assert!(changes(&[], 1).is_empty());
    }
}
