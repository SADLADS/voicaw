//! When somebody means by "tomorrow 8pm" (`client/src/utils/timePhrase.js`): English words, and numbers written any way.
//! It looks forward: a time that's gone today is tomorrow's, a weekday the next one, a day without its year the next one.

use std::sync::LazyLock;

use jiff::civil::{Date, Time};
use jiff::{Span, ToSpan, Zoned};
use regress::{Match, Regex};

use super::Order;

const MONTHS: [&str; 12] =
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// Today's own patterns, on small letters with one space between words.
struct Patterns {
    amount: Regex,
    iso: Regex,
    numbers: Regex,
    day_and_month: Regex,
    day_month_name: Regex,
    month_name_day: Regex,
    near: Regex,
    weekday: Regex,
    next: Regex,
    half_day: Regex,
    clock: Regex,
    part_of_day: Regex,
    hour: Regex,
    joining: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let of = |pattern: &str| Regex::new(pattern).expect("it's a pattern");
    let month = "(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|\
        oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
    let weekday = "(sun(?:day)?|mon(?:day)?|tue(?:s(?:day)?)?|wed(?:nesday)?|thu(?:r(?:s(?:day)?)?)?|fri(?:day)?|\
        sat(?:urday)?)";
    Patterns {
        amount: of(r"^(\d+(?:\.\d+)?|an?)\s*([a-z]+)\s*(?:and\s+|,\s*)?"),
        iso: of(r"\b(\d{4})-(\d{1,2})-(\d{1,2})\b"),
        numbers: of(r"\b(\d{1,2})[/.-](\d{1,2})[/.-](\d{2,4})\b"),
        // Only with a slash: 8.30 is a time.
        day_and_month: of(r"\b(\d{1,2})\/(\d{1,2})\b"),
        day_month_name: of(&format!(
            r"\b(\d{{1,2}})(?:st|nd|rd|th)?\s+(?:of\s+)?{month}\b(?:\s+(\d{{4}}))?"
        )),
        month_name_day: of(&format!(
            r"\b{month}\s+(\d{{1,2}})(?:st|nd|rd|th)?\b(?:,?\s+(\d{{4}}))?"
        )),
        near: of(r"\b(today|tonight|tomorrow|tmrw|tmr|yesterday)\b"),
        weekday: of(&format!(r"\b(?:(next|this|last)\s+)?{weekday}\b")),
        next: of(r"\bnext\s+(week|month|year)\b"),
        half_day: of(
            r"\b(\d{1,2})(?:[:.](\d{2}))?(?:[:.](\d{2}))?\s*(am|pm|a\.m\.?|p\.m\.?)(?![a-z])",
        ),
        clock: of(r"\b(\d{1,2})[:.](\d{2})(?:[:.](\d{2}))?\b"),
        part_of_day: of(r"\b(morning|noon|midday|afternoon|evening|tonight|night|midnight)\b"),
        hour: of(r"^(?:at\s+)?(\d{1,2})$"),
        joining: of(r"\b(at|on|the|of|in|around|by)\b|,"),
    }
});

/// How long one is.
enum Unit {
    Millis(f64),
    /// By the calendar.
    Months(i64),
}

fn unit(word: &str) -> Option<Unit> {
    Some(match word {
        "s" | "sec" | "secs" | "second" | "seconds" => Unit::Millis(1000.),
        "m" | "min" | "mins" | "minute" | "minutes" => Unit::Millis(60_000.),
        "h" | "hr" | "hrs" | "hour" | "hours" => Unit::Millis(3_600_000.),
        "d" | "day" | "days" => Unit::Millis(86_400_000.),
        "w" | "wk" | "wks" | "week" | "weeks" => Unit::Millis(604_800_000.),
        "mo" | "mon" | "mos" | "month" | "months" => Unit::Months(1),
        "y" | "yr" | "yrs" | "year" | "years" => Unit::Months(12),
        _ => return None,
    })
}

/// So much later by the clock on the wall. None past the last year there is.
fn later(at: &Zoned, by: Span) -> Option<Zoned> {
    at.datetime().checked_add(by).ok()?.to_zoned(at.time_zone().clone()).ok()
}

/// "in 2 hours 30 minutes", "in 1h30m", "2 days ago", "an hour ago".
fn relative(text: &str, now: &Zoned) -> Option<Zoned> {
    let (mut rest, sign) = match (text.strip_prefix("in "), text.strip_suffix(" ago")) {
        (Some(rest), None) => (rest, 1.),
        (None, Some(rest)) => (rest, -1.),
        _ => return None,
    };
    let mut at = now.clone();
    while !rest.is_empty() {
        let found = PATTERNS.amount.find(rest)?;
        let word = &rest[found.group(1)?];
        let amount = sign * if word.starts_with('a') { 1. } else { word.parse::<f64>().ok()? };
        at = match unit(&rest[found.group(2)?])? {
            Unit::Millis(long) => {
                let millis = at.timestamp().as_millisecond() as f64 + amount * long;
                let there = jiff::Timestamp::from_millisecond(millis as i64).ok()?;
                there.to_zoned(at.time_zone().clone())
            }
            Unit::Months(_) if amount.fract() != 0. => return None,
            // From the end of a month to the end of a shorter one.
            Unit::Months(many) => {
                let months = (amount as i64).checked_mul(many)?;
                later(&at, Span::new().try_months(months).ok()?)?
            }
        };
        rest = &rest[found.end()..];
    }
    Some(at)
}

/// What's left of the words, as they're taken out one after the other.
struct Words(String);

impl Words {
    /// The groups of the first match, which is gone then.
    fn take(&mut self, pattern: &Regex) -> Option<Taken> {
        let found = pattern.find(&self.0)?;
        let group = |at: Match| (1..=4).map(|n| Some(self.0[at.group(n)?].to_owned())).collect();
        let (before, after) = (&self.0[..found.start()], &self.0[found.end()..]);
        let rest = format!("{before} {after}").split_whitespace().collect::<Vec<_>>().join(" ");
        let taken = Taken(group(found));
        self.0 = rest;
        Some(taken)
    }
}

struct Taken(Vec<Option<String>>);

impl Taken {
    /// From 1. Empty if it isn't there.
    fn word(&self, group: usize) -> &str {
        self.0.get(group - 1).and_then(Option::as_deref).unwrap_or_default()
    }

    /// At most four digits.
    fn number(&self, group: usize) -> Option<i16> {
        self.word(group).parse().ok()
    }
}

#[derive(Clone, Copy)]
enum Day {
    /// The month from 1.
    Dated {
        year: Option<i16>,
        month: i16,
        day: i16,
    },
    FromToday(i64),
    /// From Sunday, which is 0.
    Weekday(i64, Which),
}

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Any,
    This,
    Next,
    Last,
}

/// Which of `names` begins as `word` does, from 0.
fn place(names: &[&str], word: &str) -> Option<i16> {
    let at = names.iter().position(|name| word.starts_with(name))?;
    i16::try_from(at).ok()
}

/// None if there's no such day, or one so long ago that JavaScript takes its year for another.
fn dated(year: i16, month: i16, day: i16) -> Option<Date> {
    let there = Date::new(year, month.try_into().ok()?, day.try_into().ok()?).ok()?;
    (year >= 100).then_some(there)
}

impl Day {
    /// By numbers, in the order dates are shown in.
    fn by_numbers(taken: &Taken, order: Order) -> Option<Self> {
        let (a, b, c) = (taken.number(1)?, taken.number(2)?, taken.number(3));
        let full = |year: i16| if year < 100 { 2000 + year } else { year };
        let (year, month, day) = match (order, c) {
            (Order::Mdy, _) => (c, a, b),
            (Order::Ymd, Some(day)) => (Some(a), b, day),
            _ => (c, b, a),
        };
        Some(Self::Dated { year: year.map(full), month, day })
    }

    fn date(self, today: Date) -> Option<Date> {
        match self {
            Self::FromToday(days) => today.checked_add(days.days()).ok(),
            Self::Weekday(day, which) => {
                let now = i64::from(today.weekday().to_sunday_zero_offset());
                let ahead = (day - now).rem_euclid(7);
                let ahead = match which {
                    Which::Next if ahead == 0 => 7,
                    Which::Last => ahead - 7,
                    _ => ahead,
                };
                today.checked_add(ahead.days()).ok()
            }
            Self::Dated { year: Some(year), month, day } => dated(year, month, day),
            Self::Dated { year: None, month, day } => {
                let this = dated(today.year(), month, day);
                let next = today.year() + 1;
                match (this, dated(next, month, day)) {
                    (Some(this), _) if this >= today => Some(this),
                    (_, Some(next)) => Some(next),
                    // 29 February, of a year without one.
                    (Some(_), None) => dated(next, month + 1, 1),
                    (None, None) => None,
                }
            }
        }
    }
}

/// A day, a time or both: "tomorrow 8pm", "25 dec 2026 at 9:30", "next friday".
fn absolute(text: &str, now: &Zoned, order: Order) -> Option<Zoned> {
    let patterns = &*PATTERNS;
    let mut words = Words(text.to_owned());
    // Without a time, these keep the one it is now.
    let mut keeps_time = false;
    let mut is_tonight = false;

    let mut day = if let Some(it) = words.take(&patterns.iso) {
        let (year, month, day) = (it.number(1), it.number(2)?, it.number(3)?);
        Some(Day::Dated { year, month, day })
    } else if let Some(it) =
        words.take(&patterns.numbers).or_else(|| words.take(&patterns.day_and_month))
    {
        Some(Day::by_numbers(&it, order)?)
    } else if let Some(it) = words.take(&patterns.day_month_name) {
        let month = place(&MONTHS, it.word(2))? + 1;
        Some(Day::Dated { year: it.number(3), month, day: it.number(1)? })
    } else if let Some(it) = words.take(&patterns.month_name_day) {
        let month = place(&MONTHS, it.word(1))? + 1;
        Some(Day::Dated { year: it.number(3), month, day: it.number(2)? })
    } else if let Some(it) = words.take(&patterns.near) {
        keeps_time = true;
        is_tonight = it.word(1) == "tonight";
        Some(Day::FromToday(match it.word(1) {
            "yesterday" => -1,
            "today" | "tonight" => 0,
            _ => 1,
        }))
    } else if let Some(it) = words.take(&patterns.weekday) {
        let which = match it.word(1) {
            "next" => Which::Next,
            "this" => Which::This,
            "last" => Which::Last,
            _ => Which::Any,
        };
        Some(Day::Weekday(place(&WEEKDAYS, it.word(2))?.into(), which))
    } else if let Some(it) = words.take(&patterns.next) {
        keeps_time = true;
        let there = match it.word(1) {
            "week" => now.checked_add((7 * 24).hours()).ok()?,
            "month" => later(now, 1.month())?,
            _ => later(now, 1.year())?,
        };
        let there = there.date();
        let (month, day) = (there.month().into(), there.day().into());
        Some(Day::Dated { year: Some(there.year()), month, day })
    } else {
        None
    };

    let mut time = if let Some(it) = words.take(&patterns.half_day) {
        let hour = it.number(1).filter(|hour| (1..=12).contains(hour))? % 12;
        let hour = if it.word(4).starts_with('p') { hour + 12 } else { hour };
        Some((hour, it.number(2).unwrap_or(0), it.number(3).unwrap_or(0)))
    } else if let Some(it) = words.take(&patterns.clock) {
        Some((it.number(1)?, it.number(2)?, it.number(3).unwrap_or(0)))
    } else if let Some(it) = words.take(&patterns.part_of_day) {
        let hour = match it.word(1) {
            "morning" => 9,
            "noon" | "midday" => 12,
            "afternoon" => 15,
            "evening" => 18,
            "midnight" => 0,
            _ => 20,
        };
        if hour == 0 && day.is_none() {
            day = Some(Day::FromToday(1));
        }
        Some((hour, 0, 0))
    } else {
        // "tomorrow at 8": only when it's all that's left.
        words.take(&patterns.hour).and_then(|it| Some((it.number(1)?, 0, 0)))
    };
    if is_tonight && time.is_none() {
        time = Some((20, 0, 0));
    }
    let small = |number: i16| i8::try_from(number).ok();
    let time = match time {
        Some((hour, minute, second)) => {
            Some(Time::new(small(hour)?, small(minute)?, small(second)?, 0).ok()?)
        }
        None => None,
    };
    let rest = patterns.joining.replace_all(&words.0, " ");
    if !rest.trim().is_empty() || (day.is_none() && time.is_none()) {
        return None;
    }

    let today = now.date();
    let date = day.map_or(Some(today), |day| day.date(today))?;
    let clock = now.time();
    let time = time.unwrap_or(if keeps_time {
        clock.with().subsec_nanosecond(0).build().ok()?
    } else {
        Time::midnight() + 12.hours()
    });
    let at = date.to_datetime(time).to_zoned(now.time_zone().clone()).ok()?;
    let is_gone = at < *now;
    match day {
        // Only a time: tomorrow's.
        None if is_gone => later(&at, 1.day()),
        // "friday 9am" on a Friday at 10.
        Some(Day::Weekday(_, Which::Any)) if is_gone => later(&at, 7.days()),
        _ => Some(at),
    }
}

/// None if it isn't a time. Nothing at all is now.
pub(super) fn read(phrase: &str, now: &Zoned, order: Order) -> Option<Zoned> {
    let text = phrase.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.trim_end_matches(['.', '!', '?']);
    if matches!(text, "" | "now" | "right now") {
        return Some(now.clone());
    }
    relative(text, now).or_else(|| absolute(text, now, order))
}
