//! What a chat's messages look like one under the other: which goes on with the one above it, and where a day starts
//! (`client/src/utils/messageGroups.js`).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use jiff::tz::TimeZone;

use super::message::{Body, Id, Message};
use super::plain::Webhook;
use crate::dates::Moment;

/// How long after somebody's message another one of theirs still goes on with it.
const GOES_ON_WITHIN: i64 = 7 * 60;

/// How messages are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Display {
    /// With pictures, the name and the time above the text.
    #[default]
    Cozy,
    /// The time, the name and the text on one line.
    Compact,
}

/// What's right above a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Above {
    Message,
    /// A call or a pin.
    Notice,
    /// Somebody came or left, or the group has another name or picture.
    Change,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub message: Arc<Message>,
    pub is_misplaced: bool,
    /// It has no picture, name and time of its own: they're those of the one above.
    pub goes_on: bool,
    /// The one below goes on with it.
    pub is_followed: bool,
    /// The day's date is above it.
    pub starts_day: bool,
    /// The line is above it that says what's new.
    pub starts_new: bool,
    pub above: Above,
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        let says = |row: &Self| {
            let above = (row.starts_day, row.starts_new, row.above);
            (row.is_misplaced, row.goes_on, row.is_followed, above)
        };
        Arc::ptr_eq(&self.message, &other.message) && says(self) == says(other)
    }
}

/// What the list on screen has to do for the rows to be the new ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// These are now so many others.
    Swap(Range<usize>, usize),
    /// The same one, but it may be higher or lower now.
    Changed(usize),
}

impl Message {
    /// It's told of between the messages, and isn't one.
    pub fn is_notice(&self) -> bool {
        !matches!(self.body, Body::Text(_) | Body::Unreadable | Body::Forged)
    }

    fn as_above(&self) -> Above {
        match self.body {
            Body::Call(_) | Body::Pinned => Above::Notice,
            Body::Members(_) | Body::Renamed(_) | Body::NewPicture { .. } | Body::Thread(_) => {
                Above::Change
            }
            _ => Above::Message,
        }
    }

    /// Nobody can be sure who it's from: it never passes as going on with somebody's.
    fn is_doubtful(&self) -> bool {
        self.is_unsigned || self.body == Body::Forged
    }

    /// Nobody with an account wrote it: it's from this webhook, under this name and with this picture.
    fn posed(&self) -> Option<(&Webhook, &str)> {
        Some((self.plain.as_ref()?.webhook.as_ref()?, &self.by_name))
    }

    fn goes_on_from(&self, before: &Self, is_same_day: bool) -> bool {
        let is_plain = |one: &Self| !one.is_notice() && !one.is_doubtful();
        is_same_day
            && is_plain(before)
            && is_plain(self)
            && before.by == self.by
            && before.posed() == self.posed()
            && self.parent.is_none()
            && self.plain.as_ref().is_none_or(|plain| plain.used.is_none())
            && (0..GOES_ON_WITHIN).contains(&(self.at - before.at))
    }
}

/// What a message is known by.
#[derive(PartialEq, Eq, Hash)]
enum Name<'a> {
    Id(&'a Id),
    Nonce(&'a str),
}

/// `is_misplaced`: of a message of the timeline. `new_from`: what's new starts at the first with this id or a later one.
/// The first day's date only shows once nothing older `has_more`.
pub fn rows(
    messages: &[Arc<Message>],
    is_misplaced: impl Fn(&Message) -> bool,
    has_more: bool,
    new_from: Option<i64>,
    zone: &TimeZone,
) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(messages.len());
    let mut before: Option<(&Arc<Message>, _)> = None;
    let mut new_from = new_from;
    for message in messages {
        let starts_new =
            message.id.stored().is_some_and(|id| new_from.is_some_and(|new| id >= new));
        if starts_new {
            new_from = None;
        }
        let at = Moment::within(message.at * 1000, zone);
        let day = (at.year, at.month, at.day);
        let is_same_day = before.map(|(_, of)| of == day);
        rows.push(Row {
            message: message.clone(),
            is_misplaced: is_misplaced(message),
            goes_on: !starts_new
                && before.is_some_and(|(before, of)| message.goes_on_from(before, of == day)),
            is_followed: false,
            starts_day: !is_same_day.unwrap_or(has_more),
            starts_new,
            above: before.map_or(Above::Message, |(before, _)| before.as_above()),
        });
        if let [.., above, row] = &mut *rows {
            above.is_followed = row.goes_on;
        }
        before = Some((message, day));
    }
    rows
}

/// From the old rows to the new ones, one step after the other: those that stay aren't touched, wherever others come and
/// go, so what's on screen doesn't move.
pub fn steps(old: &[Row], new: &[Row]) -> Vec<Step> {
    let mut found = HashMap::new();
    for (at, row) in new.iter().enumerate() {
        found.insert(Name::Id(&row.message.id), at);
        // It may be stored since.
        if let Some(nonce) = &row.message.nonce {
            found.insert(Name::Nonce(nonce), at);
        }
    }
    let now_at = |row: &Row| {
        let by_nonce = || found.get(&Name::Nonce(row.message.nonce.as_ref()?));
        found.get(&Name::Id(&row.message.id)).or_else(by_nonce).copied()
    };
    let (mut steps, mut changed) = (Vec::new(), Vec::new());
    // Those before these are done with. One that's further up now than one that stays is another one.
    let (mut before, mut now) = (0, 0);
    let mut swap = |gone: usize, from: usize, to: usize| {
        if gone > 0 || to > from {
            steps.push(Step::Swap(from..from + gone, to - from));
        }
    };
    for (at, row) in old.iter().enumerate() {
        let Some(to) = now_at(row).filter(|to| *to >= now) else { continue };
        swap(at - before, now, to);
        if *row != new[to] {
            changed.push(Step::Changed(to));
        }
        (before, now) = (at + 1, to + 1);
    }
    swap(old.len() - before, now, new.len());
    steps.append(&mut changed);
    steps
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::super::message::Parent;
    use super::super::plain::Plain;
    use super::*;

    fn at(day: i8, hour: i8, minute: i8) -> i64 {
        let time = date(2026, 9, day).at(hour, minute, 0, 0);
        time.to_zoned(zone()).unwrap().timestamp().as_second()
    }

    fn zone() -> TimeZone {
        TimeZone::get("Europe/London").unwrap()
    }

    fn message(id: i64, at: i64) -> Message {
        Message {
            id: Id::Stored(id),
            nonce: None,
            by: 1,
            by_name: "ann".into(),
            at,
            body: Body::Text("hi".into()),
            parent: None,
            is_edited: false,
            edited_at: None,
            pin: None,
            reactions: Vec::new(),
            embeds: Vec::new(),
            plain: None,
            is_misplaced: false,
            is_unsigned: false,
            sent_id: None,
            files: Arc::default(),
            content: "".into(),
            epoch: None,
        }
    }

    fn of(messages: Vec<Message>, has_more: bool) -> Vec<Row> {
        let messages: Vec<_> = messages.into_iter().map(Arc::new).collect();
        rows(&messages, |_| false, has_more, None, &zone())
    }

    #[test]
    fn what_is_new_starts_a_group_of_its_own() {
        let messages: Vec<_> =
            [1, 2, 4, 5].map(|id| Arc::new(message(id, at(30, 12, 0)))).into_iter().collect();
        let of = |new_from| {
            let rows = rows(&messages, |_| false, false, new_from, &zone());
            let says: Vec<_> = rows.iter().map(|row| (row.starts_new, row.goes_on)).collect();
            says
        };
        let goes_on = (false, true);
        let first = (false, false);
        assert_eq!(of(None), [first, goes_on, goes_on, goes_on]);
        // The third isn't there any more.
        assert_eq!(of(Some(3)), [first, goes_on, (true, false), goes_on]);
        assert_eq!(of(Some(9)), of(None));
    }

    // messageGroups.test.js's.
    #[test]
    fn a_message_goes_on_with_the_same_persons_before_it() {
        let first = || message(1, at(30, 12, 0));
        let goes_on = |before: Message, then: Message| of(vec![before, then], false)[1].goes_on;
        assert!(goes_on(first(), message(2, at(30, 12, 6))));
        assert!(!goes_on(first(), message(2, at(30, 12, 7))));
        assert!(!goes_on(first(), Message { by: 2, ..first() }));
        let posed = |id: i64, name: &str, picture: Option<&str>| {
            let mut plain = Plain::default();
            plain.webhook = Webhook::new(Some(id), picture);
            Message { by: 0, by_name: name.into(), plain: Some(plain.into()), ..first() }
        };
        assert!(goes_on(posed(1, "News", Some("a")), posed(1, "News", Some("a"))));
        assert!(!goes_on(posed(1, "News", None), posed(1, "News", Some("a"))));
        assert!(!goes_on(posed(1, "News", None), posed(1, "Olds", None)));
        assert!(!goes_on(posed(1, "News", None), posed(2, "News", None)));
        let parent =
            Parent { id: 5, by: None, by_name: None, body: None, system: None, webhook: None };
        assert!(!goes_on(first(), Message { parent: Some(parent), ..first() }));
        assert!(!goes_on(Message { body: Body::Pinned, ..first() }, first()));
        assert!(!goes_on(message(1, at(29, 23, 58)), message(2, at(30, 0, 1))));
        for doubtful in
            [Message { body: Body::Forged, ..first() }, Message { is_unsigned: true, ..first() }]
        {
            assert!(!goes_on(first(), doubtful.clone()));
            assert!(!goes_on(doubtful, first()));
        }
        assert!(!of(vec![first()], false)[0].goes_on);
    }

    #[test]
    fn a_new_day_starts_with_its_date() {
        let starts = |before, then| of(vec![before, then], true)[1].starts_day;
        assert!(starts(message(1, at(29, 23, 30)), message(2, at(30, 0, 15))));
        assert!(!starts(message(1, at(30, 0, 5)), message(2, at(30, 23, 55))));
        let notice = Message { body: Body::Pinned, ..message(1, at(29, 12, 0)) };
        assert!(starts(notice, message(2, at(30, 12, 0))));
        assert!(!of(vec![message(1, at(30, 12, 0))], true)[0].starts_day);
        assert!(of(vec![message(1, at(30, 12, 0))], false)[0].starts_day);
    }

    #[test]
    fn only_what_changed_is_done_again() {
        let one = |id| message(id, at(30, 12, 0) + id);
        let shared: Vec<_> = (3..8).map(|id| Arc::new(one(id))).collect();
        let make = |messages: &[Arc<Message>], more| rows(messages, |_| false, more, None, &zone());
        let old = make(&shared, true);
        assert_eq!(steps(&old, &old), []);
        // Older ones come in above: the first one now goes on with them.
        let mut older = vec![Arc::new(one(1)), Arc::new(one(2))];
        older.extend(shared.clone());
        assert_eq!(steps(&old, &make(&older, true)), [Step::Swap(0..0, 2), Step::Changed(2)]);
        // One at the end.
        let mut more = shared.clone();
        more.push(Arc::new(one(9)));
        assert_eq!(steps(&old, &make(&more, true)), [Step::Swap(5..5, 1), Step::Changed(4)]);
        // The first goes, and the next one gets its name.
        assert_eq!(steps(&old, &make(&shared[1..], true)), [Step::Swap(0..1, 0), Step::Changed(0)]);
        // One says something else.
        let mut edited = shared.clone();
        edited[2] = Arc::new(Message { body: Body::Text("ho".into()), ..one(5) });
        assert_eq!(steps(&old, &make(&edited, true)), [Step::Changed(2)]);
        // One that was on its way is stored: still the same one.
        let nonce = Some("n".into());
        let sending = Message { id: Id::Sending("n".into()), nonce: nonce.clone(), ..one(9) };
        let stored = Message { nonce, ..one(9) };
        let with = |last: Message| {
            let mut all = shared.clone();
            all.push(Arc::new(last));
            make(&all, true)
        };
        assert_eq!(steps(&with(sending), &with(stored)), [Step::Changed(5)]);
        // The first and one between are gone, and one's new: the others stay.
        let mut others = shared[1..].to_vec();
        others.remove(1);
        others.push(Arc::new(one(9)));
        assert_eq!(
            steps(&old, &make(&others, true)),
            [
                Step::Swap(0..1, 0),
                Step::Swap(1..2, 0),
                Step::Swap(3..3, 1),
                Step::Changed(0),
                Step::Changed(2),
            ]
        );
        // All of them others.
        assert_eq!(steps(&old, &make(&[Arc::new(one(20))], true)), [Step::Swap(0..5, 1)]);
        assert_eq!(steps(&[], &old), [Step::Swap(0..0, 5)]);
        assert_eq!(steps(&old, &[]), [Step::Swap(0..5, 0)]);
    }
}
