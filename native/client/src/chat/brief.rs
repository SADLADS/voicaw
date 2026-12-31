//! What a message says, in a line of plain text: over an answer to it, in a notification
//! (`summarizeAttachments` in `client/src/utils/attachmentMarkup.js`, and what's done to its text after that).

use std::sync::{Arc, LazyLock};

use regex::{Captures, Regex};
use serde_json::{Map, Value};
use url::form_urlencoded;

use super::message::Message;
use super::poll::Poll;
use crate::attachment::Address;
use crate::dates::Dates;
use crate::editor::words::is_space;
use crate::editor::{Names, from_utf16};
use crate::formatted::{Block, FURTHEST, Piece, What, read};
use crate::i18n::Language;

/// In UTF-16: more than any window has room for.
const LONGEST: usize = 300;

/// A message that was sent on: its whole text is this and a line of JSON, then the other one's.
pub struct Forward<'a> {
    /// When that was sent, in seconds.
    pub at: Option<i64>,
    pub text: &'a str,
}

impl<'a> Forward<'a> {
    pub fn read(text: &'a str) -> Option<Self> {
        let (about, text) = text.strip_prefix("fwd:v1:")?.split_once('\n')?;
        let about: Map<String, Value> = serde_json::from_str(about).ok()?;
        let at = about.get("t").and_then(Value::as_i64).filter(|at| *at > 0);
        Some(Self { at, text })
    }
}

/// A message that's to be sent on. Nobody's told whose it was, nor where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Onward {
    /// When it was sent, in seconds.
    pub at: Option<i64>,
    pub text: Arc<str>,
}

impl Onward {
    /// Of one that was sent on itself, the first one. None if it can't be: a poll's votes would stay behind.
    pub fn of(message: &Message) -> Option<Self> {
        message.id.stored()?;
        let text = message.body.text().filter(|text| !text.trim().is_empty())?;
        if let Some(forward) = Forward::read(text) {
            let is_any = !forward.text.trim().is_empty();
            return is_any.then(|| Self { at: forward.at, text: forward.text.into() });
        }
        Poll::read(text).is_none().then(|| Self { at: Some(message.at), text: text.clone() })
    }

    /// As it's sent.
    pub fn written(&self) -> String {
        let at = self.at.filter(|at| *at > 0).map(|at| format!("\"t\":{at}"));
        format!("fwd:v1:{{{}}}\n{}", at.unwrap_or_default(), self.text)
    }
}

/// A recording by itself: there's nothing written in it.
pub fn is_voice(text: &str) -> bool {
    let [Block::Paragraph(line)] = &*read(text) else { return false };
    let [Piece { what: What::Attached { address, .. }, .. }] = &**line else { return false };
    Address::read(address).is_some_and(|address| address.voice.is_some())
}

/// What's copied of it: of one that was sent on, only what it said. `now`: in milliseconds.
pub fn copied(
    text: &str,
    names: &dyn Names,
    dates: &Dates,
    language: Language,
    now: i64,
) -> String {
    let text = Forward::read(text).map_or(text, |forward| forward.text);
    with_names(&without_files(text, language), names, dates, language, now)
}

/// All of what it says, but for what's hidden in it. `now`: in milliseconds.
pub fn shortened(
    text: &str,
    names: &dyn Names,
    dates: &Dates,
    language: Language,
    now: i64,
) -> String {
    let text = without_spoilers(&without_files(text, language), language);
    with_names(&text, names, dates, language, now)
}

/// Who and what it names is as they're called now. `now`: in milliseconds.
pub fn brief(text: &str, names: &dyn Names, dates: &Dates, language: Language, now: i64) -> String {
    let text = shortened(text, names, dates, language, now);
    let words: Vec<_> = text.split(is_space).filter(|word| !word.is_empty()).collect();
    let line = words.join(" ");
    if line.is_empty() {
        return "…".into();
    }
    line[..from_utf16(&line, LONGEST)].to_owned()
}

/// What a thread that's started from this message may be called: how it starts.
pub fn thread_name(text: &str, language: Language) -> String {
    const LONGEST: usize = 40;
    static EMOJI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("<:([A-Za-z0-9_]{2,32}):[0-9]+>").expect("a pattern"));
    let text = without_files(text, language);
    let text = EMOJI.replace_all(&text, ":$1:");
    let words: Vec<_> = text.split(is_space).filter(|word| !word.is_empty()).collect();
    let line = words.join(" ");
    if line.encode_utf16().count() <= LONGEST {
        return line;
    }
    format!("{}…", &line[..from_utf16(&line, LONGEST - 1)])
}

/// A file is what it's called: its address has the key to it.
pub fn without_files(text: &str, language: Language) -> String {
    static FILE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"!\[((?:\\[^\n\r\u{2028}\u{2029}]|[^\]\\])*)\]\(([^)\s]+)\)")
            .expect("a pattern")
    });
    static ESCAPED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\(.)").expect("a pattern"));
    if let Some(forward) = Forward::read(text) {
        let text = without_files(forward.text, language);
        return format!("↪ {}", language.text("chat.forward.summary", &[("text", &text)]));
    }
    if let Some(poll) = Poll::read(text) {
        return language.text("chat.poll.summary", &[("question", &poll.question)]);
    }
    let (mut brief, mut from) = (String::with_capacity(text.len()), 0);
    for found in FILE.captures_iter(text) {
        let (whole, [name, address]) = (found.get_match(), found.extract().1);
        let is_right_after = whole.start() == from && from > 0;
        brief.push_str(&text[from..whole.start()]);
        if !is_right_after && !brief.is_empty() && !brief.ends_with(is_space) {
            brief.push(' ');
        }
        let about = address.split_once('#').map_or("", |(_, about)| about).as_bytes();
        let is = |flag| {
            form_urlencoded::parse(about)
                .find(|(key, _)| key == flag)
                .is_some_and(|(_, it)| it == "1")
        };
        if is("vm") {
            brief.push_str(&format!("🎤 {}", language.text("media.voice.summary", &[])));
        } else if is("sp") {
            // What it's called could say what's in it.
            brief.push_str("📎 spoiler");
        } else {
            let name = ESCAPED.replace_all(name, "$1");
            brief.push_str(&format!("📎 {}", if name.is_empty() { "attachment" } else { &name }));
        }
        from = whole.end();
        if !text[from..].is_empty() && !text[from..].starts_with(is_space) {
            brief.push(' ');
        }
    }
    brief.push_str(&text[from..]);
    brief
}

fn without_spoilers(text: &str, language: Language) -> String {
    const MARK: &str = "||";
    let (mut shown, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(start) = rest.find(MARK) {
        let inside = &rest[start + MARK.len()..];
        let first = inside.chars().next().filter(|first| *first != '|').map_or(0, char::len_utf8);
        match inside[first..].find(MARK) {
            Some(end) if first > 0 => {
                shown.push_str(&rest[..start]);
                shown.push_str(&language.text("chat.message.hiddenSpoiler", &[]));
                rest = &inside[first + end + MARK.len()..];
            }
            _ => {
                shown.push_str(&rest[..=start]);
                rest = &rest[start + 1..];
            }
        }
    }
    shown + rest
}

fn with_names(
    text: &str,
    names: &dyn Names,
    dates: &Dates,
    language: Language,
    now: i64,
) -> String {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        let pattern = r"<@([0-9]+)>|<@&([0-9]+)>|<#([0-9]+)>|<:([A-Za-z0-9_]{2,32}):[0-9]+>|<t:(-?[0-9]{1,13})(?::([tTdDfFR]))?>";
        Regex::new(pattern).expect("a pattern")
    });
    let unknown = |key: &str| language.text(key, &[]);
    let named = |found: &Captures| {
        let part = |group: usize| found.get(group).map(|part| part.as_str());
        if let Some(id) = part(1) {
            let name = names.person(id);
            format!("@{}", name.unwrap_or_else(|| unknown("chat.mentions.unknownUser")))
        } else if let Some(id) = part(2) {
            let name = names.role(id).map(|(name, _)| name);
            format!("@{}", name.unwrap_or_else(|| unknown("chat.mentions.deletedRole")))
        } else if let Some(id) = part(3) {
            let name = names.channel(id);
            format!("#{}", name.unwrap_or_else(|| unknown("chat.mentions.unknownChannel")))
        } else if let Some(name) = part(4) {
            format!(":{name}:")
        } else {
            let unix = part(5).and_then(|unix| unix.parse().ok());
            let style = part(6).and_then(|style| style.chars().next());
            unix.filter(|unix: &i64| unix.abs() <= FURTHEST)
                .map_or_else(|| found[0].to_owned(), |unix| dates.timestamp(unix, style, now))
        }
    };
    NAMED.replace_all(text, named).into_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::super::message::{Body, Id};
    use super::*;
    use crate::dates::Choice;
    use crate::theme::Colour;

    struct Some7;

    impl Names for Some7 {
        fn person(&self, id: &str) -> Option<String> {
            (id == "7").then(|| "Ann Smith".into())
        }
        fn role(&self, id: &str) -> Option<(String, Option<Colour>)> {
            (id == "7").then(|| ("Admins".into(), None))
        }
        fn channel(&self, id: &str) -> Option<String> {
            (id == "7").then(|| "general".into())
        }
    }

    #[test]
    fn a_thread_is_called_what_its_message_starts_with() {
        let name = |text: &str| thread_name(text, Language::English);
        assert_eq!(name("  shall we\n go <:wave:12> <@7>? "), "shall we go :wave: <@7>?");
        assert_eq!(name(&"a".repeat(40)), "a".repeat(40));
        assert_eq!(name(&"a".repeat(41)), format!("{}…", "a".repeat(39)));
        assert_eq!(name(""), "");
    }

    fn dates() -> Dates {
        Dates::new(["en-GB"], Choice::default(), Language::English)
    }

    #[test]
    fn as_todays_app() {
        let recorded = include_str!("../../../vectors/data/brief.json");
        let recorded: Value = serde_json::from_str(recorded).unwrap();
        for case in recorded["briefs"].as_array().unwrap() {
            let [text, expected] = [&case[0], &case[1]].map(|it| it.as_str().unwrap());
            assert_eq!(brief(text, &Some7, &dates(), Language::English, 0), expected, "{text}");
        }
        for case in recorded["polls"].as_array().unwrap() {
            let (text, expected) = (case[0].as_str().unwrap(), &case[1]);
            let options = |poll: &Poll| -> Vec<_> {
                let one = |one: &super::super::poll::Choice| {
                    serde_json::json!([one.id, one.text, one.emoji])
                };
                poll.options.iter().map(one).collect()
            };
            let read = Poll::read(text).map(|poll| {
                serde_json::json!({
                    "question": poll.question, "multi": poll.is_multiple, "round": poll.round, "hidden": poll.is_hidden,
                    "duration": poll.lasts, "endedAt": poll.ended_at, "options": options(&poll),
                })
            });
            assert_eq!(&read.unwrap_or_default(), expected, "{text}");
        }
    }

    #[test]
    fn sends_on_what_can_be() {
        let of = |id, text: &str| {
            Onward::of(&Message::notice(id, 1, 1_730_000_000, Body::Text(text.into())))
        };
        let stored = |text| of(Id::Stored(1), text);
        let plain = stored("a\nb").unwrap();
        assert_eq!(plain.written(), "fwd:v1:{\"t\":1730000000}\na\nb");
        // The first one's sent on, not that it was.
        let again = stored("fwd:v1:{\"t\":5}\nfirst").unwrap();
        assert_eq!(again.written(), "fwd:v1:{\"t\":5}\nfirst");
        assert_eq!(stored("fwd:v1:{}\nfirst").unwrap().written(), "fwd:v1:{}\nfirst");
        assert_eq!(Forward::read(&plain.written()).unwrap().text, "a\nb");
        assert!(stored(" \n").is_none() && stored("fwd:v1:{}\n ").is_none());
        assert!(of(Id::Sending("x".into()), "a").is_none());
    }

    #[test]
    fn copies_what_it_says() {
        let copied = |text| copied(text, &Some7, &dates(), Language::English, 0);
        assert_eq!(copied("a  <@7>\n||b|| <:cat:12>"), "a  @Ann Smith\n||b|| :cat:");
        assert_eq!(copied("fwd:v1:{}\nwhat it said"), "what it said");
        let file = "![a.png](https://s3/uploads/1.bin#v=2&k=secret)";
        assert_eq!(copied(file), "📎 a.png");
        let shortened = shortened("a\n||b||", &Some7, &dates(), Language::English, 0);
        assert_eq!(shortened, "a\n[spoiler]");
    }

    #[test]
    fn knows_a_recording() {
        let voice = "![voice.ogg](https://s3/uploads/1.bin#v=2&k=c2Vj&n=AAAAAAAAAAAAAAAA&s=9&vm=1)";
        assert!(is_voice(voice), "{:?}", read(voice));
        assert!(!is_voice(&format!("{voice} and more")));
        assert!(!is_voice(&voice.replace("&vm=1", "")) && !is_voice("words"));
    }

    #[test]
    fn times_are_as_they_read_now() {
        let brief = |text| brief(text, &Some7, &dates(), Language::English, 1_700_000_000_000);
        assert_eq!(
            brief("<t:1700003600:R>"),
            dates().timestamp(1_700_003_600, Some('R'), 1_700_000_000_000)
        );
        assert_eq!(
            brief("at <t:1700003600>"),
            format!("at {}", dates().timestamp(1_700_003_600, None, 0))
        );
        assert_eq!(brief("<t:9999999999999>"), "<t:9999999999999>");
    }
}
