use serde_json::Value;

use super::*;

/// Made by vectors/dates.mjs: what today's app writes.
const VECTORS: &str = include_str!("../../../vectors/data/dates.json");

fn dates(tag: &str, date: Order, time: Hours) -> Dates {
    let written = Box::leak(Box::new(Dates::first([tag])));
    Dates { written, choice: Choice { date, time }, language: Language::English }
}

fn strings(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|it| it.as_str().unwrap()).collect()
}

#[test]
fn every_language_writes_them_as_todays_app_does() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let zone = TimeZone::get("Europe/London").unwrap();
    let now = vectors["now"].as_i64().unwrap() * 1000;
    let mut wrong = vec![];
    for (tag, expected) in vectors["written"].as_object().unwrap() {
        let of = |date, time| dates(tag, date, time);
        let auto = of(Order::Auto, Hours::Auto);
        for each in expected["each"].as_array().unwrap() {
            let at = Moment::within(each["at"].as_i64().unwrap() * 1000, &zone);
            let mut same = |what: &str, ours: Vec<String>, theirs: Vec<&str>| {
                if ours != theirs {
                    wrong.push(format!("{tag} {what}: {ours:?}, not {theirs:?}"));
                }
            };
            let orders = [Order::Auto, Order::Dmy, Order::Mdy, Order::Ymd];
            let long = orders.map(|order| of(order, Hours::Auto).long_date(at));
            same("long", long.into(), strings(&each["long"]));
            let short = [&orders[..3]].concat();
            let short = short.iter().map(|order| of(*order, Hours::Auto).day_and_month(at));
            same("day and month", short.collect(), strings(&each["dayMonth"]));
            let times =
                [Hours::Auto, Hours::Twelve, Hours::TwentyFour].into_iter().flat_map(|it| {
                    let dates = of(Order::Auto, it);
                    [dates.time(at), dates.time_with_seconds(at)]
                });
            same("time", times.collect(), strings(&each["time"]));
            let days = [auto.weekday(at).into(), auto.short_weekday(at).into()];
            same("weekday", days.into(), strings(&each["weekday"]));
            let others = [auto.date(at), auto.month_and_year(at), auto.event(at)];
            let theirs = ["date", "month", "event"].map(|key| each[key].as_str().unwrap());
            same("others", others.into(), theirs.into());
        }
        for pair in expected["relative"].as_array().unwrap() {
            let ours = auto.relative(now + pair[0].as_i64().unwrap() * 1000, now);
            if ours != pair[1].as_str().unwrap() {
                wrong.push(format!("{tag}: {ours}, not {pair}"));
            }
        }
        let order = serde_json::to_value(auto.order()).unwrap();
        if order != expected["order"] {
            wrong.push(format!("{tag}: {order}, not {}", expected["order"]));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
}

#[test]
fn any_moment_is_the_day_it_is_in_every_calendar() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let zone = TimeZone::get("Europe/London").unwrap();
    for (tag, expected) in vectors["far"].as_object().unwrap() {
        let dates = dates(tag, Order::Auto, Hours::TwentyFour);
        for pair in expected.as_array().unwrap() {
            let at = Moment::within(pair[0].as_i64().unwrap(), &zone);
            let ours = format!("{} {}", dates.event(at), dates.date(at));
            assert_eq!(ours, pair[1].as_str().unwrap(), "{tag} {pair}");
        }
    }
}

#[test]
fn typed_dates_are_read() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    for case in vectors["parsed"].as_array().unwrap() {
        let order = serde_json::from_value(case[0].clone()).unwrap();
        for pair in case[1].as_array().unwrap() {
            let ours = dates("en-GB", order, Hours::Auto).parse(pair[0].as_str().unwrap());
            assert_eq!(ours.map(|it| it.to_string()).as_deref(), pair[1].as_str(), "{case}");
        }
    }
}

#[test]
fn the_computers_language_is_found_however_its_written() {
    let tag = |system: &str| Written::of_system(system).map(|written| written.tag);
    assert_eq!(tag("en_US.UTF-8"), Some("en"));
    assert_eq!(tag("zh-Hant-TW"), Some("zh-TW"));
    assert_eq!(tag("zh-Hant"), Some("zh-Hant"));
    assert_eq!(tag("sr_RS@latin"), Some("sr-Latn"));
    assert_eq!(tag("ru-RU"), Some("ru"));
    assert_eq!(tag("C"), None);
    assert_eq!(Dates::first(["C"]).pieces[Piece::Date as usize], "{dd}/{mm}/{y}");
}

#[test]
fn relative_ones_change_when_they_say() {
    let dates = dates("en-GB", Order::Auto, Hours::Auto);
    for start in [-40_000_000_000, -90_000_000, -3_000_000, -1000, 0, 50_000, 4_000_000, 90_000_000]
    {
        // Now goes on, past the moment itself.
        let mut now = 0;
        for _ in 0..60 {
            let says = dates.relative(start, now);
            let stays = i64::try_from(stays(start, now).as_millis()).unwrap();
            assert_eq!(dates.relative(start, now + (stays - 12).max(0)), says, "{start} {now}");
            assert_ne!(dates.relative(start, now + stays + 1), says, "{start} {now}");
            now += stays + 1;
        }
    }
}

/// Made by vectors/phrases.mjs.
#[test]
fn reads_times_in_words_as_todays_app_does() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../vectors/data/phrases.json")).unwrap();
    let zone = TimeZone::get("Europe/London").unwrap();
    let mut wrong = vec![];
    for case in vectors["read"].as_array().unwrap() {
        let order = serde_json::from_value(case["order"].clone()).unwrap();
        let now = Timestamp::from_millisecond(case["now"].as_i64().unwrap()).unwrap();
        let now = now.to_zoned(zone.clone());
        let found = case["found"].as_array().unwrap();
        for (phrase, expected) in strings(&vectors["phrases"]).into_iter().zip(found) {
            let ours = phrase::read(phrase, &now, order).map(|it| it.timestamp().as_millisecond());
            if ours != expected.as_i64() {
                wrong.push(format!("{phrase} at {now}, {order:?}: {ours:?}, not {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
