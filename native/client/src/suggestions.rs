//! What's offered for what's being typed in a message (`hooks/useEditorSuggestions.js`): emoji for ":smi", people and
//! roles for "@na", channels for "#gen", and a time for "@time tomorrow 8pm".

use std::sync::LazyLock;

use icu_normalizer::DecomposingNormalizerBorrowed;
use regex::Regex;

use crate::editor::{Content, Object};
use crate::emoji::{self, Added, Emoji};
use crate::theme::Colour;

const EMOJI: usize = 8;
const MOST: usize = 10;
/// Named "time", under the times for "@time" itself.
const NAMED_TIME: usize = 3;
/// How many people are offered at least when there are roles as well, and how many roles at most.
const LEAST_PEOPLE: usize = 5;
const MOST_ROLES: usize = 3;
/// What a time can be written as, the most useful first.
const STYLES: [char; 7] = ['f', 'F', 'R', 't', 'T', 'd', 'D'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: i64,
    /// As they're shown.
    pub name: String,
    pub username: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub colour: Option<Colour>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub name: String,
    /// What it's under.
    pub category: Option<String>,
    /// Not everybody sees it.
    pub is_private: bool,
}

/// Who and what can be mentioned in a chat.
#[derive(Clone, Debug, Default)]
pub struct Mentionable {
    pub people: Vec<Person>,
    pub roles: Vec<Role>,
    /// Everybody at once.
    pub everyone: bool,
    /// In their guild's order.
    pub channels: Vec<Channel>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Emoji(&'static Emoji),
    /// One of a guild's own.
    Added(Added),
    Person(Person),
    Role(Role),
    /// `everyone` or `here`.
    Everyone(&'static str),
    Channel(Channel),
    /// In seconds since 1970, and what it's written as.
    Time(i64, char),
    /// "@time" itself, for "@ti".
    TimeWords,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Emoji,
    Mention,
    Channel,
    Time,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggested {
    pub kind: Kind,
    /// What's looked for: ":smi", "na", "gen" or "tomorrow 8pm".
    pub query: String,
    /// None: the words after "@time" aren't a time.
    pub items: Vec<Item>,
    /// What's been typed of it, in place of which goes what's picked.
    pub typed: String,
}

fn first(pattern: &Regex, text: &str) -> Option<String> {
    Some(pattern.captures(text)?.get(1)?.as_str().to_owned())
}

macro_rules! pattern {
    ($name:ident, $pattern:literal) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("it's a pattern"));
    };
}

// After a space, a bracket or nothing: not "12:30", "https://", "a@b" or "a#b".
pattern!(EMOJI_QUERY, r"(?:^|[\s(\[{])(:[A-Za-z0-9_+-]{2,})$");
pattern!(MENTION_QUERY, r"(?:^|[\s(\[{])(@[^\s@<>]{0,32})$");
pattern!(CHANNEL_QUERY, r"(?:^|[\s(\[{])(#[^\s#<>]{0,100})$");
pattern!(TIME_QUERY, r"(?:^|[\s(\[{])(@[Tt][Ii][Mm][Ee](?:\s[^@<>\n]{0,80})?)$");
pattern!(WHOLE_EMOJI, r"(?:^|[\s(\[{])(:[A-Za-z0-9_+-]+:)$");

/// The better the lower.
fn rank(name: &str, wanted: &str) -> Option<u8> {
    match name.to_lowercase().find(wanted) {
        Some(0) => Some(0),
        Some(_) => Some(1),
        None => None,
    }
}

/// Without case and accents, so that "Émile" is beside "Emma".
pub(crate) fn alphabetical(name: &str) -> String {
    pattern!(MARKS, r"\p{M}");
    let name = DecomposingNormalizerBorrowed::new_nfd().normalize(name);
    MARKS.replace_all(&name, "").to_lowercase()
}

impl Mentionable {
    fn people(&self, wanted: &str, most: usize) -> impl Iterator<Item = Item> + use<> {
        let of = |person: &Person| {
            let ranks = [rank(&person.name, wanted), rank(&person.username, wanted)];
            ranks.into_iter().flatten().min()
        };
        let found = self.people.iter().filter_map(|one| Some((of(one)?, one)));
        let mut found: Vec<_> = found.collect();
        found.sort_by_cached_key(|(rank, one)| (*rank, alphabetical(&one.name)));
        found.truncate(most);
        found.into_iter().map(|(_, one)| Item::Person(one.clone())).collect::<Vec<_>>().into_iter()
    }

    /// People, then roles, then everybody.
    fn search(&self, wanted: &str, most: usize) -> Vec<Item> {
        let wanted = wanted.to_lowercase();
        let roles = self.roles.iter().filter_map(|one| Some((rank(&one.name, &wanted)?, one)));
        let mut roles: Vec<_> = roles.collect();
        roles.sort_by_cached_key(|(rank, one)| (*rank, alphabetical(&one.name)));
        let roles = roles.into_iter().take(MOST_ROLES).map(|(_, one)| Item::Role(one.clone()));
        let all = ["everyone", "here"].into_iter();
        let all = all.filter(|name| self.everyone && name.contains(&wanted)).map(Item::Everyone);
        let others: Vec<_> = roles.chain(all).collect();
        let room = most.saturating_sub(others.len()).max(LEAST_PEOPLE).min(most);
        self.people(&wanted, room).chain(others).take(most).collect()
    }

    fn channels(&self, wanted: &str) -> Vec<Item> {
        let wanted = wanted.to_lowercase();
        let found = self.channels.iter().filter_map(|one| Some((rank(&one.name, &wanted)?, one)));
        let mut found: Vec<_> = found.collect();
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().take(MOST).map(|(_, one)| Item::Channel(one.clone())).collect()
    }
}

/// `before`: the line up to the cursor. `dismissed`: what was typed when somebody didn't want any. `who` is only asked if a
/// mention's typed, `added` for guilds' own emoji (what they're to be like, and how many), and `read` for when some words are, in seconds since 1970.
pub fn suggest(
    before: &str,
    dismissed: Option<&str>,
    added: impl Fn(&str, usize) -> Vec<Added>,
    who: impl Fn() -> Mentionable,
    read: impl Fn(&str) -> Option<i64>,
) -> Option<Suggested> {
    let typed = |pattern| first(pattern, before).filter(|typed| Some(&**typed) != dismissed);
    let suggested = |kind, typed: String, items: Vec<Item>| {
        let query = if kind == Kind::Emoji { typed.clone() } else { typed[1..].to_owned() };
        (!items.is_empty()).then_some(Suggested { kind, query, items, typed })
    };
    let emoji = typed(&EMOJI_QUERY).and_then(|typed| {
        let wanted = &typed[1..];
        let found = added(wanted, EMOJI).into_iter().map(Item::Added);
        let found = found.chain(emoji::search(wanted, EMOJI).into_iter().map(Item::Emoji));
        let found = found.take(EMOJI).collect();
        suggested(Kind::Emoji, typed, found)
    });
    if emoji.is_some() {
        return emoji;
    }
    let channels = || {
        let typed = typed(&CHANNEL_QUERY)?;
        let found = who().channels(&typed[1..]);
        suggested(Kind::Channel, typed, found)
    };
    if let Some(typed) = typed(&TIME_QUERY) {
        let phrase = typed.get("@time".len()..).unwrap_or_default();
        let times = read(phrase).into_iter();
        let mut items: Vec<_> =
            times.flat_map(|at| STYLES.map(|style| Item::Time(at, style))).collect();
        if phrase.is_empty() {
            // Somebody may be called so.
            items.extend(who().people("time", NAMED_TIME));
        }
        let query = phrase.trim().to_owned();
        let time = Suggested { kind: Kind::Time, query, items, typed };
        return if time.items.is_empty() { channels().or(Some(time)) } else { Some(time) };
    }
    let Some(typed) = typed(&MENTION_QUERY) else { return channels() };
    let query = &typed[1..];
    let is_towards_time =
        (1..4).contains(&query.len()) && "time".starts_with(&query.to_lowercase());
    let mut items = who().search(query, MOST - usize::from(is_towards_time));
    items.extend(is_towards_time.then_some(Item::TimeWords));
    suggested(Kind::Mention, typed, items)
}

impl Item {
    /// What goes in place of what was typed. `tone`: of the emoji's skin.
    pub fn written(&self, tone: u8) -> Content {
        let object = match self {
            Self::Emoji(one) => return Content::plain(&format!("{} ", one.in_tone(tone))),
            Self::Added(one) => Object::CustomEmoji { id: one.id.clone(), name: one.name.clone() },
            Self::Everyone(name) => return Content::plain(&format!("@{name} ")),
            Self::TimeWords => return Content::plain("@time "),
            Self::Person(one) => Object::Person { id: one.id.to_string(), name: one.name.clone() },
            Self::Role(one) => {
                Object::Role { id: one.id.clone(), name: one.name.clone(), colour: one.colour }
            }
            Self::Channel(one) => Object::Channel { id: one.id.clone(), name: one.name.clone() },
            Self::Time(at, style) => Object::Time { unix: at.to_string(), style: Some(*style) },
        };
        let mut content = Content::from(object);
        content.push(&Content::plain(" "));
        content
    }
}

/// The emoji that a line ends with by its name, `:smile:`, and how long that is. `added`: the one of a guild's own that's
/// called so.
pub fn named_emoji(before: &str, added: impl Fn(&str) -> Option<Added>) -> Option<(usize, Item)> {
    let typed = first(&WHOLE_EMOJI, before)?;
    let name = &typed[1..typed.len() - 1];
    let drawn = emoji::named(&name.to_lowercase()).and_then(emoji::find).map(Item::Emoji);
    Some((typed.len(), drawn.or_else(|| added(name).map(Item::Added))?))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// Made by vectors/phrases.mjs.
    fn vectors() -> Value {
        serde_json::from_str(include_str!("../../vectors/data/phrases.json")).unwrap()
    }

    fn text(value: &Value) -> String {
        value.as_str().map_or_else(|| value.to_string(), str::to_owned)
    }

    fn all(value: &Value) -> impl Iterator<Item = &Value> {
        value.as_array().unwrap().iter()
    }

    fn people(value: &Value) -> Vec<Person> {
        let person = |one: &Value| Person {
            id: one[0].as_i64().unwrap(),
            name: text(&one[1]),
            username: text(&one[2]),
        };
        all(value).map(person).collect()
    }

    #[test]
    fn finds_who_todays_app_does() {
        let vectors = vectors();
        let role = |one: &Value| Role { id: text(&one[0]), name: text(&one[1]), colour: None };
        for case in all(&vectors["mentions"]) {
            let everyone = case["everyone"] == true;
            let who = Mentionable {
                people: people(&vectors["people"][case["group"].as_u64().unwrap() as usize]),
                roles: all(&vectors["roles"]).filter(|_| everyone).map(role).collect(),
                everyone,
                channels: Vec::new(),
            };
            let most = case["limit"].as_u64().unwrap() as usize;
            let found = who.search(case["query"].as_str().unwrap(), most).into_iter();
            let found = found.map(|item| match item {
                Item::Person(one) => json!(["user", one.id, one.name]),
                Item::Role(one) => json!(["role", one.id.parse::<i64>().unwrap(), one.name]),
                Item::Everyone(name) => json!(["everyone", null, name]),
                other => panic!("{other:?}"),
            });
            let found: Vec<_> = found.collect();
            assert_eq!(json!(found), case["found"], "{case}");
        }
        let channel = |one: &Value| Channel {
            id: text(&one[0]),
            name: text(&one[1]),
            category: None,
            is_private: false,
        };
        let channels = all(&vectors["channels"]["all"]).map(channel).collect();
        let who = Mentionable { channels, ..Mentionable::default() };
        for (query, expected) in vectors["channels"]["found"].as_object().unwrap() {
            let found = who.channels(query).into_iter();
            let found = found.map(|item| match item {
                Item::Channel(one) => one.id.parse::<i64>().unwrap(),
                other => panic!("{other:?}"),
            });
            assert_eq!(json!(found.collect::<Vec<_>>()), *expected, "{query}");
        }
    }

    /// A guild's own.
    fn blob(wanted: &str, _: usize) -> Vec<Added> {
        let one = Added { id: "7".into(), name: "blob_smile".into(), guild: "Club".into() };
        Vec::from_iter(one.name.contains(wanted).then_some(one))
    }

    fn offered(before: &str, dismissed: Option<&str>) -> Option<Suggested> {
        let person = |id, name: &str| Person { id, name: name.into(), username: name.into() };
        let general =
            Channel { id: "5".into(), name: "general".into(), category: None, is_private: false };
        let who = || Mentionable {
            people: vec![person(1, "tim"), person(2, "timer"), person(3, "ann")],
            channels: vec![general.clone()],
            ..Mentionable::default()
        };
        let read = |words: &str| (!words.contains(['b', '#'])).then_some(100);
        suggest(before, dismissed, blob, who, read)
    }

    #[test]
    fn only_what_is_being_typed() {
        let of = |before| offered(before, None).map(|it| (it.kind, it.query, it.items.len()));
        assert_eq!(of("hi :smi"), Some((Kind::Emoji, ":smi".into(), 8)));
        assert_eq!(of("(:SMI"), Some((Kind::Emoji, ":SMI".into(), 8)));
        for nothing in ["", "hi", "12:30", "https://a", ":s", ":xyzzy", "a@b", "a#gen", "@zz", "#x"]
        {
            assert_eq!(of(nothing), None, "{nothing}");
        }
        assert_eq!(of("@"), Some((Kind::Mention, String::new(), 3)));
        assert_eq!(of("hi @an"), Some((Kind::Mention, "an".into(), 1)));
        assert_eq!(of("#GEN"), Some((Kind::Channel, "GEN".into(), 1)));
        // Two people and "@time", which then has seven times and one of them.
        assert_eq!(of("@Ti"), Some((Kind::Mention, "Ti".into(), 3)));
        assert_eq!(of("@time"), Some((Kind::Time, String::new(), 8)));
        assert_eq!(of("@timer"), Some((Kind::Mention, "timer".into(), 1)));
        assert_eq!(of("@time tomorrow "), Some((Kind::Time, "tomorrow".into(), 7)));
        assert_eq!(of("@time banana"), Some((Kind::Time, "banana".into(), 0)));
        assert_eq!(of("me@time"), None);
        assert_eq!(of("@time #gen"), Some((Kind::Channel, "gen".into(), 1)));
        assert_eq!(of("@time #x"), Some((Kind::Time, "#x".into(), 0)));
        assert_eq!(of("@time with @an"), Some((Kind::Mention, "an".into(), 1)));
        assert_eq!(of("@time tomorrow :smi").map(|it| it.0), Some(Kind::Emoji));
        assert_eq!(of("@time tomorrow :xyzzy").map(|it| it.0), Some(Kind::Time));
        for typed in [":smi", "@an", "#gen", "@time", "@time banana"] {
            assert_eq!(offered(typed, Some(typed)), None, "{typed}");
        }
    }

    #[test]
    fn what_is_picked_goes_in() {
        let written = |before: &str, at: usize| {
            let it = offered(before, None).unwrap();
            (it.typed, it.items[at].written(1).message())
        };
        assert_eq!(written("see @an", 0), ("@an".into(), "<@3> ".into()));
        assert_eq!(written("@ti", 2), ("@ti".into(), "@time ".into()));
        assert_eq!(written("(@time 8pm", 2), ("@time 8pm".into(), "<t:100:R> ".into()));
        assert_eq!(written("#g", 0), ("#g".into(), "<#5> ".into()));
        assert_eq!(written(":smi", 0), (":smi".into(), "<:blob_smile:7> ".into()));
        assert_eq!(written(":wave", 0), (":wave".into(), "👋🏻 ".into()));
        assert_eq!(Item::Everyone("here").written(0).message(), "@here ");
    }

    #[test]
    fn a_whole_name_is_its_emoji() {
        let added = |name: &str| blob(name, 1).into_iter().find(|one| one.name == name);
        let named = |before| {
            let (long, one) = named_emoji(before, added)?;
            Some((long, one.written(0).message()))
        };
        assert_eq!(named("ok :Smile:"), Some((7, "😄 ".into())));
        assert_eq!(named(":+1:"), Some((4, "👍 ".into())));
        assert_eq!(named(":blob_smile:"), Some((12, "<:blob_smile:7> ".into())));
        assert_eq!(named(":Blob_smile:"), None);
        for nothing in [":smile", "a:smile:", ":xyzzy:", "::", "12:30:"] {
            assert_eq!(named(nothing), None, "{nothing}");
        }
    }
}
