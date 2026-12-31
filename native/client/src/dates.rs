//! Dates and times as their reader wants them: the computer's way, or as chosen in Settings -> Date & time
//! (`client/src/utils/dateFormat.js`). Every one the app shows is written here.

use std::sync::OnceLock;
use std::time::Duration;

use jiff::{Timestamp, civil, tz::TimeZone};
use serde::{Deserialize, Serialize};

use crate::i18n::Language;

mod phrase;
#[cfg(test)]
mod tests;
pub mod typed;

/// How each language writes them, made by assets/dates.mjs, which says what's in it.
const TABLE: &str = include_str!("../../assets/dates.txt");

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    #[default]
    Auto,
    Dmy,
    Mdy,
    Ymd,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub enum Hours {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "12")]
    Twelve,
    #[serde(rename = "24")]
    TwentyFour,
}

/// What's chosen in Settings.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Choice {
    pub date: Order,
    pub time: Hours,
}

/// A moment by the clock and the calendar on the wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub year: i64,
    /// From 1, as the day.
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// From Sunday, which is 0.
    pub weekday: u8,
}

/// The calendar's the same again after so many years, to the day of the week.
const CYCLE_YEARS: i64 = 400;
const CYCLE_MILLIS: i64 = 146_097 * 86_400_000;

impl Moment {
    /// `at`: milliseconds since 1970, of any date that JavaScript has.
    pub fn here(at: i64) -> Self {
        Self::within(at, &TimeZone::system())
    }

    /// Midnight of that day.
    pub fn on(day: civil::Date) -> Self {
        Self {
            year: i64::from(day.year()),
            month: day.month().unsigned_abs(),
            day: day.day().unsigned_abs(),
            hour: 0,
            minute: 0,
            second: 0,
            weekday: day.weekday().to_sunday_zero_offset().unsigned_abs(),
        }
    }

    pub fn within(at: i64, zone: &TimeZone) -> Self {
        // Years with more digits than the library has are those of another cycle.
        let cycles = if at.unsigned_abs() < 7000 * 365 * 86_400_000 {
            0
        } else {
            // Long ago, one from before there were time zones.
            at.div_euclid(CYCLE_MILLIS) + if at < 0 { 10 } else { 0 }
        };
        let near = Timestamp::from_millisecond(at - cycles * CYCLE_MILLIS).unwrap_or_default();
        let there = zone.to_datetime(near);
        let small = |number: i8| number.unsigned_abs();
        Self {
            year: i64::from(there.year()) + cycles * CYCLE_YEARS,
            month: small(there.month()),
            day: small(there.day()),
            hour: small(there.hour()),
            minute: small(there.minute()),
            second: small(there.second()),
            weekday: small(there.weekday().to_sunday_zero_offset()),
        }
    }
}

/// Which piece of a language is what, as `PIECES` in dates.mjs.
#[derive(Clone, Copy)]
enum Piece {
    Digits = 0,
    Calendar = 1,
    Date = 2,
    Long = 3,
    DayMonth = 4,
    MonthYear = 5,
    /// For each of the three before, and by themselves.
    Months = 6,
    Weekday = 10,
    ShortWeekday = 11,
    /// Without seconds, with them, the hours, and the halves of the day. For each of [`Hours`].
    Time = 12,
    Kinds = 24,
    Large = 25,
    /// For each unit, before now and after.
    Relative = 26,
    /// Yesterday, and the day before.
    PastDays = 36,
}

const PIECES: usize = 37;

struct Written {
    tag: &'static str,
    pieces: [&'static str; PIECES],
}

impl Written {
    fn find(tag: &str) -> Option<Self> {
        let (pieces, languages) = TABLE.split_once("\n\n")?;
        let (tag, numbers) = languages
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find(|(own, _)| own.eq_ignore_ascii_case(tag))?;
        let all: Vec<_> = pieces.lines().collect();
        let mut found = [""; PIECES];
        for (place, number) in found.iter_mut().zip(numbers.split(' ')) {
            *place = all.get(number.parse::<usize>().ok()?)?;
        }
        Some(Self { tag, pieces: found })
    }

    /// `tag`: as Windows has it (`zh-Hant-TW`), or Linux (`sr_RS.UTF-8@latin`).
    fn of_system(tag: &str) -> Option<Self> {
        let (tag, variant) = tag.split_once('@').unwrap_or((tag, ""));
        let mut parts = tag.split('.').next()?.split(['-', '_']);
        let language = parts.next()?;
        let (mut script, mut country) = (None, None);
        for part in parts {
            match part.len() {
                4 => script = Some(part),
                2 | 3 => country = country.or(Some(part)),
                _ => {}
            }
        }
        let script = script.or(match variant {
            "latin" => Some("Latn"),
            "cyrillic" => Some("Cyrl"),
            _ => None,
        });
        let with = |part: Option<&str>| Self::find(&format!("{language}-{}", part?));
        with(country)
            .filter(|_| variant.is_empty())
            .or_else(|| with(script))
            .or_else(|| Self::find(language))
    }
}

/// Cheap to copy, and to tell from another.
#[derive(Clone, Copy)]
pub struct Dates {
    written: &'static Written,
    choice: Choice,
    /// The app's own, for what isn't a number.
    language: Language,
}

impl PartialEq for Dates {
    fn eq(&self, other: &Self) -> bool {
        let of = |it: &Self| (it.written.tag, it.choice, it.language);
        of(self) == of(other)
    }
}

const MINUTE: f64 = 60.;
const HOUR: f64 = 3600.;
const DAY: f64 = 86_400.;
const MONTH: f64 = 30.44 * DAY;
const YEAR: f64 = 365.25 * DAY;
/// Nearer than this it's a few seconds.
const SOON: f64 = 45.;
/// Each unit, and from how far off it's the next one.
const UNITS: [(f64, f64); 5] = [
    (MINUTE, 45. * MINUTE),
    (HOUR, 22. * HOUR),
    (DAY, 26. * DAY),
    (MONTH, 11. * MONTH),
    (YEAR, f64::INFINITY),
];

impl Dates {
    /// `system`: the languages the computer's set to, the first one first. They're only looked at the first time, as
    /// they don't change while the app runs.
    pub fn new<'a>(
        system: impl IntoIterator<Item = &'a str>,
        choice: Choice,
        language: Language,
    ) -> Self {
        static WRITTEN: OnceLock<Written> = OnceLock::new();
        let written = WRITTEN.get_or_init(|| Self::first(system));
        Self { written, choice, language }
    }

    /// As British English if it's one that nobody has a table of.
    fn first<'a>(system: impl IntoIterator<Item = &'a str>) -> Written {
        let first = system.into_iter().next().and_then(Written::of_system);
        let written = first.or_else(|| Written::find("en-GB")).or_else(|| Written::find("en"));
        written.unwrap_or(Written { tag: "", pieces: [""; PIECES] })
    }

    fn piece(&self, piece: Piece, after: usize) -> &'static str {
        self.written.pieces.get(piece as usize + after).copied().unwrap_or_default()
    }

    /// One of a list.
    fn one(&self, piece: Piece, after: usize, index: usize) -> &'static str {
        self.piece(piece, after).split('|').nth(index).unwrap_or_default()
    }

    /// In the language's own digits.
    fn number(&self, number: impl ToString) -> String {
        let digits = self.piece(Piece::Digits, 0);
        let own = |it: char| it.to_digit(10).and_then(|digit| digits.chars().nth(digit as usize));
        number.to_string().chars().map(|it| own(it).unwrap_or(it)).collect()
    }

    /// `form`: one of the three with a month's name.
    fn in_words(&self, form: Piece, at: Moment) -> String {
        let names = form as usize - Piece::Long as usize;
        self.fill(self.piece(form, 0), at, |month| self.one(Piece::Months, names, month))
    }

    fn fill(&self, pattern: &str, at: Moment, month: impl Fn(usize) -> &'static str) -> String {
        let (year, number, day) = match self.piece(Piece::Calendar, 0) {
            "buddhist" => (at.year + 543, at.month, at.day),
            "persian" => persian(at),
            // There's no year 0: before 1 comes 1 before it.
            _ => (if at.year < 1 { 1 - at.year } else { at.year }, at.month, at.day),
        };
        fill(pattern, |name| match name {
            "y" => self.number(year),
            "m" => self.number(number),
            "mm" => self.number(two(number)),
            "month" => month(usize::from(number) - 1).to_string(),
            "d" => self.number(day),
            "dd" => self.number(two(day)),
            _ => String::new(),
        })
    }

    /// 30/09/2026.
    pub fn date(&self, at: Moment) -> String {
        let Moment { year, month, day, .. } = at;
        match self.choice.date {
            Order::Auto => self.fill(self.piece(Piece::Date, 0), at, |_| ""),
            Order::Dmy => format!("{day:02}/{month:02}/{year}"),
            Order::Mdy => format!("{month:02}/{day:02}/{year}"),
            Order::Ymd => format!("{year}-{month:02}-{day:02}"),
        }
    }

    /// The month by itself, which in some languages is another word than in a date.
    fn month(&self, at: Moment) -> String {
        self.fill("{month}", at, |month| self.one(Piece::Months, 3, month))
    }

    /// 11 September 2026: the days in a chat.
    pub fn long_date(&self, at: Moment) -> String {
        let Moment { year, day, .. } = at;
        match self.choice.date {
            Order::Auto => self.in_words(Piece::Long, at),
            Order::Dmy => format!("{day} {} {year}", self.month(at)),
            Order::Mdy => format!("{} {day}, {year}", self.month(at)),
            Order::Ymd => self.date(at),
        }
    }

    /// 6 October.
    pub fn day_and_month(&self, at: Moment) -> String {
        match self.choice.date {
            Order::Dmy => format!("{} {}", at.day, self.month(at)),
            Order::Mdy => format!("{} {}", self.month(at), at.day),
            Order::Auto | Order::Ymd => self.in_words(Piece::DayMonth, at),
        }
    }

    /// October 2026.
    pub fn month_and_year(&self, at: Moment) -> String {
        self.in_words(Piece::MonthYear, at)
    }

    /// 16:37.
    pub fn time(&self, at: Moment) -> String {
        self.clock(at, 0)
    }

    pub fn time_with_seconds(&self, at: Moment) -> String {
        self.clock(at, 1)
    }

    fn clock(&self, at: Moment, seconds: usize) -> String {
        let from = 4 * self.choice.time as usize;
        let hour = usize::from(at.hour);
        fill(self.piece(Piece::Time, from + seconds), |name| match name {
            "h" => self.one(Piece::Time, from + 2, hour).to_string(),
            "min" => self.number(two(at.minute)),
            "s" => self.number(two(at.second)),
            "half" => self.one(Piece::Time, from + 3, hour).to_string(),
            _ => String::new(),
        })
    }

    /// 30/09/2026, 16:37.
    pub fn date_and_time(&self, at: Moment) -> String {
        format!("{}, {}", self.date(at), self.time(at))
    }

    pub fn weekday(&self, at: Moment) -> &'static str {
        self.one(Piece::Weekday, 0, at.weekday.into())
    }

    /// Tue.
    pub fn short_weekday(&self, at: Moment) -> &'static str {
        self.one(Piece::ShortWeekday, 0, at.weekday.into())
    }

    /// Tuesday 6 October 2026, 20:00: when something's on.
    pub fn event(&self, at: Moment) -> String {
        format!("{} {}, {}", self.weekday(at), self.long_date(at), self.time(at))
    }

    /// In 8 hours, or 3 days ago. Both in milliseconds.
    pub fn relative(&self, at: i64, now: i64) -> String {
        let seconds = seconds_until(at, now);
        let Some((unit, count)) = in_units(seconds.abs()) else {
            let key = if seconds >= 0. { "soon" } else { "justNow" };
            let text = self.language.plain(&format!("common.relativeTime.{key}"));
            return text.unwrap_or_default().to_string();
        };
        self.counted(unit, count, seconds > 0.)
    }

    /// `unit`: which of [`UNITS`].
    fn counted(&self, unit: usize, count: u64, is_coming: bool) -> String {
        // The kinds of numbers go round each hundred.
        let known = if count < 200 { count } else { 100 + count % 100 };
        let kind = self.piece(Piece::Kinds, 0).as_bytes().get(known as usize);
        let kind = usize::from(kind.map_or(5, |kind| kind.saturating_sub(b'0')));
        let form = self.one(Piece::Relative, 2 * unit + usize::from(is_coming), kind);
        fill(form, |_| self.number(self.grouped(count)))
    }

    /// When somebody was last here, both in seconds: "Last seen yesterday".
    pub fn last_seen(&self, at: i64, now: i64) -> String {
        let seconds = u64::try_from(now.saturating_sub(at)).unwrap_or(0);
        let (minutes, hours, days) = (seconds / 60, seconds / 3600, seconds / 86_400);
        let when = match (minutes, hours, days) {
            (0, ..) => return self.language.text("app.presence.lastSeenJustNow", &[]),
            (_, 0, _) => self.counted(0, minutes, false),
            (_, _, 0) => self.counted(1, hours, false),
            (.., 1..7) => match self.one(Piece::PastDays, 0, days as usize - 1) {
                "" => self.counted(2, days, false),
                word => word.to_owned(),
            },
            _ => {
                let date = self.date(Moment::here(at.saturating_mul(1000)));
                return self.language.text("app.presence.lastSeenOn", &[("date", &date)]);
            }
        };
        self.language.text("app.presence.lastSeen", &[("when", &when)])
    }

    /// 1,234, where it's written so.
    pub fn grouped(&self, count: u64) -> String {
        let digits = count.to_string();
        if digits.len() < 4 {
            return digits;
        }
        let pattern = self.one(Piece::Large, 0, usize::from(digits.len() > 4));
        let mut left = digits.chars().rev().peekable();
        let mut written = Vec::new();
        for place in pattern.chars().rev() {
            if left.peek().is_none() {
                break;
            }
            written.extend(if place == '0' { left.next() } else { Some(place) });
        }
        written.extend(left);
        written.iter().rev().collect()
    }

    /// `<t:unix:style>` in a message.
    pub fn timestamp(&self, unix: i64, style: Option<char>, now: i64) -> String {
        let millis = unix.saturating_mul(1000);
        let at = Moment::here(millis);
        match style {
            Some('t') => self.time(at),
            Some('T') => self.time_with_seconds(at),
            Some('d') => self.date(at),
            Some('D') => self.long_date(at),
            Some('F') => self.event(at),
            Some('R') => self.relative(millis, now),
            _ => format!("{}, {}", self.long_date(at), self.time(at)),
        }
    }

    /// The order a date's typed in.
    pub fn order(&self) -> Order {
        if self.choice.date != Order::Auto {
            return self.choice.date;
        }
        let pattern = self.piece(Piece::Date, 0);
        let place = |name: &str| pattern.find(name);
        let (year, month, day) = (place("{y"), place("{m"), place("{d"));
        if year < month && month < day {
            Order::Ymd
        } else if month < day && day < year {
            Order::Mdy
        } else {
            Order::Dmy
        }
    }

    /// When "tomorrow 8pm" is, or anything like it in English, in seconds since 1970. `now`: in milliseconds. None if it
    /// isn't a time.
    pub fn read(&self, phrase: &str, now: i64) -> Option<i64> {
        let now = Timestamp::from_millisecond(now).ok()?.to_zoned(TimeZone::system());
        let at = phrase::read(phrase, &now, self.order())?;
        Some(at.timestamp().as_millisecond().div_euclid(1000))
    }

    /// A typed date: 2026-09-30 always, else its numbers in the order dates are shown in.
    pub fn parse(&self, text: &str) -> Option<civil::Date> {
        let text = text.trim();
        let mut parts = text.strip_suffix('.').unwrap_or(text).split(['-', '/', '.']);
        let mut next = |longest| {
            let part = parts.next()?;
            let is_number = part.bytes().all(|it| it.is_ascii_digit());
            (is_number && (1..=longest).contains(&part.len())).then_some(part)
        };
        let first = next(4)?;
        let (second, third) = (next(2), next(4));
        let (a, b, c) = (first.parse().ok()?, second?.parse().ok()?, third?.parse().ok()?);
        if parts.next().is_some() {
            return None;
        }
        let order = if first.len() == 4 { Order::Ymd } else { self.order() };
        let (year, month, day): (i16, i16, i16) = match order {
            Order::Ymd => (a, b, c),
            Order::Mdy => (c, a, b),
            Order::Dmy | Order::Auto => (c, b, a),
        };
        let date = civil::Date::new(year, month.try_into().ok()?, day.try_into().ok()?).ok()?;
        (year >= 1000).then_some(date)
    }
}

fn two(number: u8) -> String {
    format!("{number:02}")
}

fn fill(pattern: &str, value: impl Fn(&str) -> String) -> String {
    let mut parts = pattern.split('{');
    let mut text = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (name, rest) = part.split_once('}').unwrap_or((part, ""));
        text.push_str(&value(name));
        text.push_str(rest);
    }
    text
}

fn seconds_until(at: i64, now: i64) -> f64 {
    at.saturating_sub(now) as f64 / 1000.
}

/// How many of which unit it is, unless it's seconds.
fn in_units(seconds: f64) -> Option<(usize, u64)> {
    if seconds < SOON {
        return None;
    }
    let unit = UNITS.iter().position(|(_, below)| seconds < *below)?;
    Some((unit, (seconds / UNITS[unit].0).round().max(1.) as u64))
}

/// How long [`Dates::relative`] stays the same.
pub fn stays(at: i64, now: i64) -> Duration {
    let seconds = seconds_until(at, now);
    let far = seconds.abs();
    let is_coming = seconds >= 0.;
    let left = match in_units(far) {
        None if is_coming => far,
        None => SOON - far,
        Some((unit, count)) => {
            let (size, below) = UNITS[unit];
            let above = if unit == 0 { SOON } else { UNITS[unit - 1].1 };
            if is_coming {
                far - ((count as f64 - 0.5) * size).max(above)
            } else {
                ((count as f64 + 0.5) * size).min(below) - far
            }
        }
    };
    // A little after, to be past it.
    Duration::from_secs_f64(left.max(0.) + 0.01)
}

/// The Persian calendar's year, month and day, as Chrome works them out: 8 leap years in 33.
fn persian(at: Moment) -> (i64, u8, u8) {
    let month = i64::from(at.month);
    // Days since the calendar's first, by way of a year that starts in March.
    let (year, month) = if month < 3 { (at.year - 1, month + 9) } else { (at.year, month - 3) };
    let days = 365 * year + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (153 * month + 2) / 5
        + i64::from(at.day)
        - 306
        - 226_895;
    let year = 1 + (33 * days + 3).div_euclid(12_053);
    let day = days - (365 * (year - 1) + (8 * year + 21).div_euclid(33));
    let month = if day < 216 { day / 31 } else { (day - 6) / 30 };
    let before = if month < 6 { 31 * month } else { 30 * month + 6 };
    let small = |number: i64| u8::try_from(number + 1).unwrap_or(1);
    (year, small(month), small(day - before))
}
