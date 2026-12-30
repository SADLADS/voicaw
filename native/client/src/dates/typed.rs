//! A date and a time that somebody types, a part at a time, as a browser's own fields have it (`<input type="date">` and
//! `"time"`). Each part can be empty.

use jiff::{Timestamp, ToSpan, civil, tz::TimeZone};

use super::{Dates, Order, Piece};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    /// Before noon or after it, where hours are counted twice.
    Half,
}

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// More of the same part may come.
    Stays,
    /// It can't: the next part's typed in.
    Next,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    parts: [Option<i16>; 6],
    /// Which part is being typed in, and how many digits of it there are.
    typing: Option<(Part, u8)>,
    counts_twice: bool,
}

impl Typed {
    /// `at`: in seconds. `counts_twice`: twelve hours, and twelve more.
    pub fn new(at: i64, counts_twice: bool, zone: &TimeZone) -> Self {
        let at = Timestamp::from_second(at).unwrap_or_default();
        let there = zone.to_datetime(at);
        let mut this = Self { parts: [None; 6], typing: None, counts_twice };
        this.set_date(there.date());
        this.set_time(there.time());
        this
    }

    pub fn part(&self, part: Part) -> Option<i16> {
        self.parts[part as usize]
    }

    pub fn counts_twice(&self) -> bool {
        self.counts_twice
    }

    fn set(&mut self, part: Part, to: Option<i16>) {
        self.parts[part as usize] = to;
    }

    pub fn set_date(&mut self, date: civil::Date) {
        self.set(Part::Year, Some(date.year()));
        self.set(Part::Month, Some(date.month().into()));
        self.set(Part::Day, Some(date.day().into()));
        self.typing = None;
    }

    pub fn set_time(&mut self, time: civil::Time) {
        let hour = i16::from(time.hour());
        let shown = if self.counts_twice { (hour + 11) % 12 + 1 } else { hour };
        self.set(Part::Hour, Some(shown));
        self.set(Part::Minute, Some(time.minute().into()));
        self.set(Part::Half, Some(hour / 12));
        self.typing = None;
    }

    fn range(&self, part: Part) -> (i16, i16) {
        match part {
            Part::Year => (1, 9999),
            Part::Month => (1, 12),
            Part::Day => (1, 31),
            Part::Hour if self.counts_twice => (1, 12),
            Part::Hour => (0, 23),
            Part::Minute => (0, 59),
            Part::Half => (0, 1),
        }
    }

    /// The keyboard went somewhere else: what's typed next starts again.
    pub fn stop(&mut self) {
        // Not a part of a year or a month 0 that nothing followed.
        if let Some((part, _)) = self.typing.take()
            && self.part(part).is_some_and(|it| it < self.range(part).0)
        {
            self.set(part, None);
        }
    }

    pub fn digit(&mut self, part: Part, digit: u8) -> After {
        if part == Part::Half {
            return After::Stays;
        }
        let digit = i16::from(digit);
        let (least, most) = self.range(part);
        let longest = if part == Part::Year { 4 } else { 2 };
        let so_far = self.typing.filter(|(typing, _)| *typing == part);
        let (before, count) = match so_far {
            Some((_, count)) if count < longest => (self.part(part).unwrap_or(0), count),
            _ => (0, 0),
        };
        let mut now = before * 10 + digit;
        if now > most {
            now = digit;
        }
        self.set(part, Some(now));
        self.typing = Some((part, count + 1));
        // Another digit wouldn't fit, or there's no room for one.
        if count + 1 < longest && now * 10 <= most {
            return After::Stays;
        }
        if now < least {
            self.set(part, None);
            self.typing = None;
            return After::Stays;
        }
        self.typing = None;
        After::Next
    }

    pub fn set_half(&mut self, is_after_noon: bool) {
        self.set(Part::Half, Some(is_after_noon.into()));
    }

    pub fn clear(&mut self, part: Part) {
        self.set(part, None);
        self.typing = None;
    }

    /// Up or down, round its ends. An empty one starts from now.
    pub fn step(&mut self, part: Part, by: i16, now: &Self) {
        let (least, most) = self.range(part);
        let to = match self.part(part) {
            Some(it) => (it + by - least).rem_euclid(most - least + 1) + least,
            None if part == Part::Year => now.part(part).unwrap_or(least),
            None => {
                if by > 0 {
                    least
                } else {
                    most
                }
            }
        };
        self.set(part, Some(to));
        self.typing = None;
    }

    /// None while a part's empty, or there's no such day.
    pub fn date(&self) -> Option<civil::Date> {
        let small = |part| i8::try_from(self.part(part)?).ok();
        let year = self.part(Part::Year)?;
        civil::Date::new(year, small(Part::Month)?, small(Part::Day)?).ok()
    }

    pub fn time(&self) -> Option<civil::Time> {
        let hour = self.part(Part::Hour)?;
        let hour = if self.counts_twice { hour % 12 + 12 * self.part(Part::Half)? } else { hour };
        let minute = i8::try_from(self.part(Part::Minute)?).ok()?;
        civil::Time::new(i8::try_from(hour).ok()?, minute, 0, 0).ok()
    }

    /// In seconds since 1970. A time that a clock skips is as much later, and of one it has twice it's the first.
    pub fn at(&self, zone: &TimeZone) -> Option<i64> {
        let there = self.date()?.to_datetime(self.time()?).to_zoned(zone.clone()).ok()?;
        Some(there.timestamp().as_second())
    }
}

/// The days of a month in six weeks, from the first of the week it starts in.
pub fn weeks_of(month: civil::Date, starts_on_sunday: bool) -> Vec<civil::Date> {
    let first = month.first_of_month();
    let before = match starts_on_sunday {
        true => first.weekday().to_sunday_zero_offset(),
        false => first.weekday().to_monday_zero_offset(),
    };
    let start = first.saturating_sub(i64::from(before).days());
    (0..42_i64).map(|day| start.saturating_add(day.days())).collect()
}

impl Dates {
    /// Whether hours are shown as twelve and twelve more.
    pub fn counts_twice(&self) -> bool {
        self.piece(Piece::Time, 4 * self.choice.time as usize).contains("{half}")
    }

    /// AM, or PM.
    pub fn half(&self, is_after_noon: bool) -> &'static str {
        let hour = if is_after_noon { 15 } else { 9 };
        self.one(Piece::Time, 4 * self.choice.time as usize + 3, hour)
    }

    /// The parts of a date in the order they're shown in, and what's between them.
    pub fn parts(&self) -> ([Part; 3], &'static str) {
        let order = match self.order() {
            Order::Ymd => [Part::Year, Part::Month, Part::Day],
            Order::Mdy => [Part::Month, Part::Day, Part::Year],
            Order::Dmy | Order::Auto => [Part::Day, Part::Month, Part::Year],
        };
        let between = match self.choice.date {
            Order::Auto => {
                let after = self.piece(Piece::Date, 0).split_once('}').map(|(_, after)| after);
                after.and_then(|after| after.split('{').next()).map_or("/", str::trim)
            }
            Order::Ymd => "-",
            Order::Dmy | Order::Mdy => "/",
        };
        (order, if between.is_empty() { "/" } else { between })
    }

    /// Whether a week in a calendar starts on Sunday: where most of those who have this language do so.
    pub fn starts_on_sunday(&self) -> bool {
        const THEY_DO: [&str; 14] = [
            "en", "en-CA", "en-IN", "en-IL", "en-ZA", "es-MX", "fr-CA", "he", "hi", "ja", "ja-JP",
            "ko", "pt", "th",
        ];
        THEY_DO.contains(&self.written.tag)
    }
}
