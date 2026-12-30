//! What's typed in the box that searches a chat (`utils/searchQuery.js`): words, "exact phrases", and filters such as `from:ann`,
//! `has:link` and `before:20/10/2026`, with what's offered for them.

use std::sync::LazyLock;

use jiff::ToSpan;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::chat::{HAS, Wanted};
use crate::dates::{Dates, Moment};
use crate::editor::from_utf16;
use crate::i18n::Language;
use crate::search::{Context, quote_value, search_context, split_query};
use crate::suggestions::Person;

/// The most people that are offered.
const MOST: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    From,
    Mentions,
    Has,
    Before,
    After,
}

impl Filter {
    /// In the order they're offered in.
    pub const ALL: [Self; 5] = [Self::From, Self::Mentions, Self::Has, Self::Before, Self::After];

    /// As it's typed, in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::From => "from",
            Self::Mentions => "mentions",
            Self::Has => "has",
            Self::Before => "before",
            Self::After => "after",
        }
    }

    /// It takes a day, which is picked in a calendar.
    pub fn is_day(self) -> bool {
        matches!(self, Self::Before | Self::After)
    }

    fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.name() == name)
    }

    /// As it's written in the box.
    fn with(self, value: &str) -> String {
        format!("{}:{} ", self.name(), quote_value(value))
    }

    /// The day as dates are shown, or 2026-10-27 if that wouldn't be read as the same day.
    pub fn with_day(self, day: Date, dates: &Dates) -> String {
        let shown = dates.date(Moment::on(day));
        let is_read = dates.parse(&shown) == Some(day);
        self.with(&if is_read { shown } else { day.to_string() })
    }
}

fn names() -> &'static [String] {
    static NAMES: LazyLock<Vec<String>> =
        LazyLock::new(|| Filter::ALL.map(|it| it.name().to_owned()).to_vec());
    &NAMES
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub wanted: Wanted,
    /// What can't be looked for, in words.
    pub problems: Vec<String>,
}

impl Read {
    /// There's nothing to look for, and nothing wrong.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// By username, else by what they're called if only one is.
fn find(name: &str, people: &[Person]) -> Option<i64> {
    let wanted = name.to_lowercase();
    if let Some(one) = people.iter().find(|it| it.username.to_lowercase() == wanted) {
        return Some(one.id);
    }
    let mut called = people.iter().filter(|it| it.name.to_lowercase() == wanted);
    let first = called.next()?;
    called.next().is_none().then_some(first.id)
}

/// `today`: for the example of a date.
pub fn read(
    query: &str,
    people: &[Person],
    dates: &Dates,
    language: Language,
    today: Date,
    zone: &TimeZone,
) -> Read {
    let (words, filters) = split_query(query, names());
    let mut read = Read { wanted: Wanted { words, ..Wanted::default() }, problems: Vec::new() };
    let wanted = &mut read.wanted;
    let starts = |day: Date| Some(day.to_zoned(zone.clone()).ok()?.timestamp().as_second());
    for (name, value) in filters {
        let Some(filter) = Filter::of(name) else { continue };
        let problem = match filter {
            Filter::From | Filter::Mentions => {
                let who = find(value.strip_prefix('@').unwrap_or(&value), people);
                let all =
                    if filter == Filter::From { &mut wanted.by } else { &mut wanted.mentions };
                match who {
                    Some(who) if all.contains(&who) => continue,
                    Some(who) => {
                        all.push(who);
                        continue;
                    }
                    None => language.text("guilds.search.noMember", &[("name", &value)]),
                }
            }
            Filter::Has => {
                let value = value.to_lowercase();
                if let Some((_, bit)) = HAS.iter().find(|(name, _)| *name == value) {
                    wanted.has |= bit;
                    continue;
                }
                let all = HAS.map(|(name, _)| name).join(", ");
                language.text("guilds.search.hasValues", &[("values", &all)])
            }
            Filter::Before | Filter::After => {
                // That day is left out by both. The strictest of several counts.
                let time = dates.parse(&value).and_then(|day| match filter {
                    Filter::Before => starts(day),
                    _ => starts(day.checked_add(1.day()).ok()?),
                });
                match time {
                    Some(time) if filter == Filter::Before => {
                        wanted.before = Some(wanted.before.map_or(time, |it| it.min(time)));
                        continue;
                    }
                    Some(time) => {
                        wanted.after = Some(wanted.after.map_or(time, |it| it.max(time)));
                        continue;
                    }
                    None => {
                        let example = dates.date(Moment::on(today));
                        let values: &crate::i18n::Values =
                            &[("key", &name), ("value", &value), ("example", &example)];
                        language.text("guilds.search.badDate", values)
                    }
                }
            }
        };
        read.problems.push(problem);
    }
    read
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Filter(Filter),
    Has(&'static str),
    Person(Person),
}

/// For the word before the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    /// Whose value it is. None: the filters themselves.
    pub filter: Option<Filter>,
    /// All of the word, and its value.
    pub typed: String,
    pub value: String,
    pub items: Vec<Item>,
}

impl Offered {
    /// What's written instead of what's typed.
    pub fn written(&self, at: usize) -> Option<String> {
        Some(match (self.items.get(at)?, self.filter) {
            (Item::Filter(filter), _) => format!("{}:", filter.name()),
            (Item::Has(value), _) => Filter::Has.with(value),
            (Item::Person(person), filter) => filter?.with(&person.username),
        })
    }

    /// It's already what would be written.
    pub fn is_typed(&self, at: usize) -> bool {
        self.written(at).is_some_and(|it| it.trim().to_lowercase() == self.typed.to_lowercase())
    }
}

/// `before`: what's before the cursor. For a day, nothing's offered but the calendar.
pub fn offer(before: &str, people: impl FnOnce() -> Vec<Person>) -> Option<Offered> {
    let (context, start) = search_context(before, names())?;
    let typed = before[from_utf16(before, start as usize)..].to_owned();
    let (filter, value) = match context {
        Context::Keys(prefix) => {
            let items = Filter::ALL.into_iter().filter(|it| it.name().starts_with(&prefix));
            let items = items.map(Item::Filter).collect();
            return Some(Offered { filter: None, typed, value: prefix, items });
        }
        Context::Value(name, value) => (Filter::of(name)?, value),
    };
    let wanted = value.to_lowercase();
    let wanted = wanted.strip_prefix(['@', '#']).unwrap_or(&wanted);
    let is_it = |name: &str| name.to_lowercase().starts_with(wanted);
    let items = match filter {
        Filter::From | Filter::Mentions => {
            let all = people().into_iter().filter(|it| is_it(&it.username) || is_it(&it.name));
            all.take(MOST).map(Item::Person).collect()
        }
        Filter::Has => HAS.iter().filter(|it| is_it(it.0)).map(|it| Item::Has(it.0)).collect(),
        Filter::Before | Filter::After => Vec::new(),
    };
    Some(Offered { filter: Some(filter), typed, value: value.to_owned(), items })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::dates::Choice;
    use crate::search::{IMAGE, LINK, POLL};

    fn people() -> Vec<Person> {
        let one = |id, username: &str, name: &str| Person {
            id,
            name: name.into(),
            username: username.into(),
        };
        vec![one(1, "alice", "Alice Smith"), one(2, "bob", "bob"), one(3, "bobby", "Rob")]
    }

    fn dates() -> Dates {
        Dates::new(["en-GB"], Choice::default(), Language::English)
    }

    fn zone() -> TimeZone {
        TimeZone::get("Europe/Amsterdam").unwrap()
    }

    fn read(query: &str) -> Read {
        let today = date(2026, 12, 30);
        super::read(query, &people(), &dates(), Language::English, today, &zone())
    }

    fn start(day: Date) -> Option<i64> {
        Some(day.to_zoned(zone()).unwrap().timestamp().as_second())
    }

    fn written(before: &str) -> Vec<String> {
        let Some(offered) = offer(before, people) else { return Vec::new() };
        (0..offered.items.len()).filter_map(|at| offered.written(at)).collect()
    }

    #[test]
    fn filters_are_taken_out_and_the_words_stay() {
        let found = read("pizza from:alice has:Image mentions:@bob tonight");
        let wanted = Wanted {
            words: "pizza tonight".into(),
            by: vec![1],
            mentions: vec![2],
            has: IMAGE,
            ..Wanted::default()
        };
        assert_eq!(found, Read { wanted, problems: vec![] });
        assert_eq!(read("from:alice has:poll has:link").wanted.has, POLL | LINK);
        // Only words, in a chat.
        assert_eq!(read("in:general pizza").wanted.words, "in:general pizza");
        assert_eq!(read("xfrom:alice").wanted.words, "xfrom:alice");
        assert_eq!(read("\"exact words\" from:").wanted.words, "\"exact words\"");
    }

    #[test]
    fn people_are_found_by_what_they_are_called_if_only_one_is() {
        assert_eq!(read("from:\"Alice Smith\"").wanted.by, [1]);
        assert_eq!(read("from:rob").wanted.by, [3]);
        assert_eq!(read("FROM:Bob from:bob").wanted.by, [2]);
        let mut two = people();
        two[0].name = "Rob".into();
        assert_eq!(find("rob", &two), None);
    }

    #[test]
    fn says_what_it_does_not_know() {
        let problems = read("from:nobody has:sticker has:embed before:yesterday").problems;
        assert_eq!(problems[0], "No member called nobody");
        assert!(problems[1].starts_with("has: can be link, file"));
        assert_eq!(problems[1], problems[2]);
        assert_eq!(problems[3], "before: needs a date, such as 30/12/2026 (not yesterday)");
        assert_eq!(read("after:2026-02-30").problems.len(), 1);
    }

    #[test]
    fn nothing_is_nothing() {
        assert!(read("from:").is_empty() && read("   ").is_empty());
        assert!(!read("has:link").is_empty() && !read("before:2026-10-20").is_empty());
        assert!(!read("from:nobody").is_empty());
    }

    #[test]
    fn days_are_left_out_themselves() {
        let wanted = read("before:2026-10-20 after:2026-10-01 after:2026-09-01").wanted;
        assert_eq!(wanted.before, start(date(2026, 10, 20)));
        assert_eq!(wanted.after, start(date(2026, 10, 2)));
        assert_eq!(read("after:31/12/2026").wanted.after, start(date(2027, 1, 1)));
    }

    #[test]
    fn filters_are_offered_in_an_empty_box_and_for_how_one_starts() {
        assert_eq!(written(""), ["from:", "mentions:", "has:", "before:", "after:"]);
        assert_eq!(written("pizza M"), ["mentions:"]);
        assert!(offer("pizza ", people).is_none() && offer("pizza", people).is_none());
        assert!(offer("i", people).is_none());
    }

    #[test]
    fn values_are_offered_for_a_filter() {
        assert_eq!(written("from:bo"), ["from:bob ", "from:bobby "]);
        assert_eq!(written("mentions:@ro"), ["mentions:bobby "]);
        assert_eq!(written("has:").len(), 7);
        assert_eq!(written("has:vi"), ["has:video "]);
        assert!(written("has:e").is_empty());
        let offered = offer("é pizza from:BOB", people).unwrap();
        assert_eq!((&*offered.typed, &*offered.value), ("from:BOB", "BOB"));
        assert!(offered.is_typed(0) && !offered.is_typed(1));
    }

    #[test]
    fn a_picked_day_is_read_as_that_day() {
        let offered = offer("pizza before:", people).unwrap();
        assert_eq!((offered.filter, &*offered.value), (Some(Filter::Before), ""));
        assert!(offered.items.is_empty());
        let day = date(2026, 1, 5);
        let written = Filter::After.with_day(day, &dates());
        assert_eq!(written, "after:05/01/2026 ");
        assert_eq!(read(&written).wanted.after, start(date(2026, 1, 6)));
    }
}
