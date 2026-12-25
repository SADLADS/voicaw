// Searching DMs, group DMs and notes on the device: what a message gives search, whether it
// matches a search, and the search box's language. Ported from client/src/utils/messageSearch.js
// and searchQuery.js, which are now wrappers over this (looking up people, channels and dates
// stays there). What a message gives search is the same as guild search's
// server/searchText.js; messageSearch.test.js checks they agree.
//
// The words of a message are stored on people's devices and compared with those of later
// searches, so they must never come out differently. Plain ASCII text is split here; anything
// else through the page's own Unicode tables (`Page`), as before (and Rust's would be big).

use crate::json::{self, Reader, Value};
use std::borrow::Cow;

pub const LINK: u32 = 1;
pub const FILE: u32 = 4;
pub const IMAGE: u32 = 8;
pub const VIDEO: u32 = 16;
pub const SOUND: u32 = 32;
pub const POLL: u32 = 64;
pub const FORWARD: u32 = 128;

const POLL_PREFIX: &str = "poll:v1:";
const FORWARD_PREFIX: &str = "fwd:v1:";

/// What the page provides: text folded for search (NFKD, marks removed, lower case) with every
/// run of anything but letters and digits as one space.
pub trait Page {
    fn fold(&self, text: &str) -> String;
}

// What JavaScript's `\s` and `trim` take for a space.
fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

/// Words as the server's index sees them, space separated.
pub fn words(text: &str, page: &impl Page) -> String {
    if !text.is_ascii() {
        return page.fold(text).trim_matches(' ').to_owned();
    }
    let mut out = String::with_capacity(text.len());
    for word in text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().map(|c| c.to_ascii_lowercase()));
    }
    out
}

// ---------------------------------------------------------------- what a message is

fn poll(text: &str) -> Option<Value<'_>> {
    json::parse(text.strip_prefix(POLL_PREFIX)?).filter(|v| matches!(v, Value::Object(_) | Value::Array(_)))
}

// A forward's text (utils/forwardMarkup.js): what it forwards.
fn forwarded(text: &str) -> Option<&str> {
    let (header, inner) = text.strip_prefix(FORWARD_PREFIX)?.split_once('\n')?;
    matches!(json::parse(header)?, Value::Object(_)).then_some(inner)
}

struct Embed<'a> {
    start: usize,
    end: usize,
    alt: &'a str,
    url: &'a str,
}

// `![alt](url)` at `start` (utils/attachmentMarkup.js; `\` escapes a character in alt).
fn embed_at(text: &str, start: usize) -> Option<Embed<'_>> {
    let alt_start = start + 2;
    let mut chars = text[alt_start..].char_indices();
    let alt_end = loop {
        match chars.next()? {
            (i, ']') => break alt_start + i,
            (_, '\\') => {
                if matches!(chars.next()?.1, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                    return None;
                }
            }
            _ => {}
        }
    };
    let rest = text[alt_end + 1..].strip_prefix('(')?;
    let len = rest.find(|c| c == ')' || is_space(c))?;
    if len == 0 || !rest[len..].starts_with(')') {
        return None;
    }
    let url_start = alt_end + 2;
    Some(Embed { start, end: url_start + len + 1, alt: &text[alt_start..alt_end], url: &rest[..len] })
}

fn embeds(text: &str) -> Vec<Embed<'_>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(i) = text[at..].find("![") {
        match embed_at(text, at + i) {
            Some(embed) => {
                at = embed.end;
                found.push(embed);
            }
            None => at += i + 2,
        }
    }
    found
}

// `text` with every embed as what `write` puts there.
fn replace_embeds<'a>(text: &'a str, embeds: &[Embed], write: impl Fn(&Embed, &mut String)) -> Cow<'a, str> {
    if embeds.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for embed in embeds {
        out.push_str(&text[at..embed.start]);
        write(embed, &mut out);
        at = embed.end;
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

// One name or value of a link's parameters, as URLSearchParams reads it.
fn decode_param(text: &str) -> Cow<'_, str> {
    if !text.contains(['%', '+']) {
        return Cow::Borrowed(text);
    }
    let bytes = text.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|b| (*b as char).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 2;
            }
            (b'+', ..) => out.push(b' '),
            (byte, ..) => out.push(byte),
        }
        i += 1;
    }
    Cow::Owned(String::from_utf8_lossy(&out).into_owned())
}

fn embed_bits(url: &str) -> u32 {
    let fragment = url.split_once('#').map_or("", |(_, f)| f);
    // (URLSearchParams leaves out a `?` at the start.)
    let fragment = fragment.strip_prefix('?').unwrap_or(fragment);
    let (mut version, mut key, mut media) = (false, false, None);
    for part in fragment.split('&') {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        match &*decode_param(name) {
            "v" => version = true,
            "k" => key = true,
            "t" if media.is_none() => {
                media = Some(match decode_param(value).split('/').next() {
                    Some("image") => IMAGE,
                    Some("video") => VIDEO,
                    Some("audio") => SOUND,
                    _ => 0,
                })
            }
            _ => {}
        }
    }
    if version && key {
        FILE | media.unwrap_or(0)
    } else {
        IMAGE
    }
}

// `/\bhttps?:\/\/\S/i`
fn has_link(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.match_indices("://").any(|(i, _)| {
        let scheme = [5, 4].into_iter().find(|len| {
            i >= *len && bytes[i - len..i].eq_ignore_ascii_case(if *len == 5 { b"https" } else { b"http" })
        });
        let Some(len) = scheme else { return false };
        let boundary = i == len || !(bytes[i - len - 1].is_ascii_alphanumeric() || bytes[i - len - 1] == b'_');
        boundary && text[i + 3..].chars().next().is_some_and(|c| !is_space(c))
    })
}

// What's left once forwards are opened (a forward of a forward too), and whether there was one.
fn open_forwards(mut text: &str) -> (&str, bool) {
    let mut any = false;
    while let Some(inner) = forwarded(text) {
        text = inner;
        any = true;
    }
    (text, any)
}

/// A message's text -> its `has:` bits.
pub fn search_has(content: &str) -> u32 {
    let (text, is_forward) = open_forwards(content);
    let forward = if is_forward { FORWARD } else { 0 };
    if poll(text).is_some() {
        return forward | POLL;
    }
    let embeds = embeds(text);
    let bits = embeds.iter().fold(forward, |bits, e| bits | embed_bits(e.url));
    let link = has_link(&replace_embeds(text, &embeds, |_, out| out.push(' ')));
    bits | if link { LINK } else { 0 }
}

// Takes `\` off the character after it.
fn unescape(alt: &str, out: &mut String) {
    let mut chars = alt.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
    }
}

// Custom emoji (`<:name:id>`) by name, mentions (`<@id>`, `<@&id>`, `<#id>`) as a space.
fn plain_tags(text: &str) -> Cow<'_, str> {
    if !text.contains('<') {
        return Cow::Borrowed(text);
    }
    fn digits_end(s: &str) -> Option<usize> {
        let len = s.bytes().take_while(u8::is_ascii_digit).count();
        (len > 0 && s.as_bytes().get(len) == Some(&b'>')).then_some(len + 1)
    }
    // The tag at the start of `s`: (its name, how long it is).
    fn tag(s: &str) -> Option<(Option<&str>, usize)> {
        if let Some(rest) = s.strip_prefix("<:") {
            let len = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
            let id = rest[len..].strip_prefix(':').filter(|_| len > 0)?;
            return Some((Some(&rest[..len]), 2 + len + 1 + digits_end(id)?));
        }
        let prefix = ["<@&", "<@", "<#"].into_iter().find(|p| s.starts_with(p))?;
        Some((None, prefix.len() + digits_end(&s[prefix.len()..])?))
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(i) = text[at..].find('<') {
        out.push_str(&text[at..at + i]);
        at += i;
        match tag(&text[at..]) {
            Some((name, len)) => {
                out.push(' ');
                if let Some(name) = name {
                    out.push_str(name);
                    out.push(' ');
                }
                at += len;
            }
            None => {
                out.push('<');
                at += 1;
            }
        }
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

/// A message's text -> the words search sees: no mention ids, attachments by name (never their
/// key-carrying links), GIFs left out, custom emoji by name, a poll's question and answers, a
/// forward's text.
pub fn search_text(content: &str) -> String {
    let (text, _) = open_forwards(content);
    if let Some(poll) = poll(text) {
        let mut parts = vec![poll.get("q")];
        if let Some(Value::Array(options)) = poll.get("o") {
            parts.extend(options.iter().map(|o| o.get("t")));
        }
        let parts: Vec<&str> =
            parts.into_iter().flatten().filter_map(Value::as_str).filter(|s| !s.is_empty()).collect();
        return parts.join("\n");
    }
    let text = replace_embeds(text, &embeds(text), |embed, out| {
        out.push(' ');
        if !embed.url.contains("#gif") {
            unescape(embed.alt, out);
            out.push(' ');
        }
    });
    plain_tags(&text).into_owned()
}

/// What the device keeps of a message to search it.
pub fn indexed_words(content: &str, page: &impl Page) -> String {
    words(&search_text(content), page)
}

// ---------------------------------------------------------------- matching

/// One kept message, as far as matching goes.
pub struct Entry<'a> {
    pub sender: &'a str,
    pub time: f64,
    pub text: &'a str,
    pub words: &'a str,
    pub has: u32,
}

/// A search: every part that's there must match.
#[derive(Default)]
pub struct Matcher {
    // " some words", or " some words " for an exact phrase.
    phrases: Vec<String>,
    // Looked for in the message as written: mentions, and words with no letters or digits.
    likes: Vec<String>,
    pub authors: Vec<String>,
    pub has: u32,
    pub before: Option<f64>,
    pub after: Option<f64>,
}

impl Matcher {
    /// `content`: an unquoted word matches a word starting with it, a "quoted phrase" those
    /// words in a row, an emoji the message as written.
    pub fn new(content: &str, page: &impl Page) -> Self {
        let mut matcher = Matcher::default();
        let mut rest = content.trim_start_matches(is_space);
        while !rest.is_empty() {
            let quoted = rest.strip_prefix('"').and_then(|r| r.split_once('"'));
            let (part, after) = quoted.unwrap_or_else(|| rest.split_at(rest.find(is_space).unwrap_or(rest.len())));
            rest = after.trim_start_matches(is_space);
            let part = part.trim_matches(is_space);
            if part.is_empty() {
                continue;
            }
            let words = words(part, page);
            if words.is_empty() {
                matcher.likes.push(part.to_owned());
            } else {
                matcher.phrases.push(format!(" {words}{}", if quoted.is_some() { " " } else { "" }));
            }
        }
        matcher
    }

    pub fn mention(&mut self, id: &str) {
        self.likes.push(format!("<@{id}>"));
    }

    /// `padded` is only there to be used again.
    pub fn test(&self, entry: &Entry, padded: &mut String) -> bool {
        if !self.authors.is_empty() && !self.authors.iter().any(|a| a == entry.sender)
            || self.before.is_some_and(|t| entry.time >= t || entry.time.is_nan())
            || self.after.is_some_and(|t| entry.time < t || entry.time.is_nan())
            || entry.has & self.has != self.has
            || self.likes.iter().any(|l| !entry.text.contains(l))
        {
            return false;
        }
        if self.phrases.is_empty() {
            return true;
        }
        padded.clear();
        padded.extend([" ", entry.words, " "]);
        self.phrases.iter().all(|p| padded.contains(p))
    }

    pub fn matches(&self, entry: &Entry) -> bool {
        self.test(entry, &mut String::new())
    }

    /// Where in a segment (a JSON array of entries, services/searchIndex.js) the matching ones
    /// are: start, end, start, end..., in bytes. None if it isn't a segment.
    pub fn scan(&self, segment: &[u8]) -> Option<Vec<u32>> {
        let mut reader = Reader::new(std::str::from_utf8(segment).ok()?);
        let mut found = Vec::new();
        let mut padded = String::new();
        if !reader.eat(b'[') {
            return None;
        }
        if reader.eat(b']') {
            return Some(found);
        }
        loop {
            reader.space();
            let start = reader.at;
            if !reader.eat(b'{') {
                return None;
            }
            // (Not `reader.value()`: that builds an object for each entry, twice as slow.)
            let (mut sender, mut time, mut has) = (Cow::Borrowed(""), f64::NAN, 0);
            let (mut text, mut words) = (Cow::Borrowed(""), Cow::Borrowed(""));
            let mut more = !reader.eat(b'}');
            while more {
                let (key, value) = reader.field()?;
                match (&*key, value) {
                    ("s", Value::Bare(id)) => sender = Cow::Borrowed(id),
                    ("s", Value::String(id)) => sender = id,
                    ("t", Value::Bare(n)) => time = n.parse().unwrap_or(f64::NAN),
                    ("h", Value::Bare(n)) => has = n.parse().unwrap_or(0),
                    ("p", Value::String(p)) => text = p,
                    ("n", Value::String(n)) => words = n,
                    _ => {}
                }
                more = !reader.eat(b'}');
                if more && !reader.eat(b',') {
                    return None;
                }
            }
            let entry = Entry { sender: &sender, time, text: &text, words: &words, has };
            if self.test(&entry, &mut padded) {
                found.extend([start as u32, reader.at as u32]);
            }
            if reader.eat(b']') {
                return Some(found);
            }
            if !reader.eat(b',') {
                return None;
            }
        }
    }
}

// ---------------------------------------------------------------- the search box's language

fn unquote(value: &str) -> &str {
    let value = value.strip_prefix('"').unwrap_or(value);
    value.strip_suffix('"').unwrap_or(value)
}

// `key:` at the start of `text`, any case -> (the key, what follows).
fn filter_key<'a, 'k>(text: &'a str, keys: &'k [String]) -> Option<(&'k str, &'a str)> {
    keys.iter().find_map(|key| {
        let (head, rest) = (text.get(..key.len())?, text.get(key.len()..)?);
        Some((key.as_str(), rest.strip_prefix(':').filter(|_| head.eq_ignore_ascii_case(key))?))
    })
}

/// What's typed -> the words (single spaces), and the filters as (key, value), those without a
/// value left out.
pub fn split_query<'k>(query: &str, keys: &'k [String]) -> (String, Vec<(&'k str, String)>) {
    let mut content = String::with_capacity(query.len());
    let mut filters = Vec::new();
    let mut rest = query;
    // A filter starts at the beginning or after a space.
    let mut fresh = true;
    while let Some(c) = rest.chars().next() {
        if let Some((key, after)) = filter_key(rest, keys).filter(|_| fresh) {
            let len = match after.strip_prefix('"') {
                Some(quoted) => quoted.find('"').map_or(after.len(), |i| i + 2),
                None => after.find(is_space).unwrap_or(after.len()),
            };
            let value = unquote(&after[..len]).trim_matches(is_space);
            if !value.is_empty() {
                filters.push((key, value.to_owned()));
            }
            rest = &after[len..];
            fresh = false;
        } else {
            content.push(c);
            fresh = is_space(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    let words: Vec<&str> = content.split(is_space).filter(|w| !w.is_empty()).collect();
    (words.join(" "), filters)
}

/// What the word at the end of `before` (the text up to the caret) is.
#[derive(Debug, PartialEq)]
pub enum Context<'a, 'k> {
    /// The start of a filter's name (lower case), or nothing at all yet.
    Keys(String),
    /// A filter's value so far.
    Value(&'k str, &'a str),
}

/// With where that word begins, in UTF-16 units, as the page counts.
pub fn search_context<'a, 'k>(before: &'a str, keys: &'k [String]) -> Option<(Context<'a, 'k>, u32)> {
    let start = before.char_indices().rev().find(|(_, c)| is_space(*c)).map_or(0, |(i, c)| i + c.len_utf8());
    let word = &before[start..];
    let context = if let Some((key, value)) = filter_key(word, keys) {
        Context::Value(key, unquote(value))
    } else if word.is_empty() {
        if before.contains(|c| !is_space(c)) {
            return None;
        }
        Context::Keys(String::new())
    } else {
        let prefix = word.to_lowercase();
        if !keys.iter().any(|k| k.starts_with(&prefix)) {
            return None;
        }
        Context::Keys(prefix)
    };
    Some((context, before[..start].encode_utf16().count() as u32))
}

/// How a value is written in the box (quoted if it has spaces or quotes).
pub fn quote_value(value: &str) -> Cow<'_, str> {
    if value.contains(|c| c == '"' || is_space(c)) {
        Cow::Owned(format!("\"{}\"", value.replace('"', "")))
    } else {
        Cow::Borrowed(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Stands in for the page's Unicode: enough for these tests.
    struct Plain;
    impl Page for Plain {
        fn fold(&self, text: &str) -> String {
            let folded: String = text
                .to_lowercase()
                .chars()
                .map(|c| match c {
                    'è' | 'é' => 'e',
                    c if c.is_alphanumeric() => c,
                    _ => ' ',
                })
                .collect();
            folded.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
        }
    }

    const PHOTO: &str = "![holiday.jpg](https://s3.example/a/b#v=1&k=KEY&t=image/jpeg) look";

    fn keys() -> Vec<String> {
        ["from", "mentions", "in", "has"].map(String::from).to_vec()
    }

    #[test]
    fn knows_what_a_message_has() {
        assert_eq!(search_has(PHOTO), FILE | IMAGE);
        assert_eq!(search_has("![x](https://a.example/b#v=1&k=K&t=video%2Fmp4)"), FILE | VIDEO);
        assert_eq!(search_has("![GIF](https://a.example/g.gif#gif) HTTPS://b.example"), IMAGE | LINK);
        assert_eq!(search_has("xhttps://a.example https:// é"), 0);
        assert_eq!(search_has("éhttp://a"), LINK);
        assert_eq!(search_has("![a](b c) ![](u)"), IMAGE);
        assert_eq!(search_has("![a\\] b](u)"), IMAGE);
        assert_eq!(search_has("poll:v1:{\"q\":\"https://a.example\"}"), POLL);
        assert_eq!(search_has("poll:v1:{broken"), 0);
        assert_eq!(search_has("fwd:v1:{\"t\":1}\nfwd:v1:{}\nhttps://a.example"), FORWARD | LINK);
        assert_eq!(search_has("fwd:v1:[]\nhi"), 0);
        // A chain of forwards mustn't run out of stack.
        assert_eq!(search_has(&"fwd:v1:{}\n".repeat(50_000)), FORWARD);
    }

    #[test]
    fn keeps_words_and_never_keys() {
        assert_eq!(indexed_words(PHOTO, &Plain), "holiday jpg look");
        assert_eq!(indexed_words("hi <@12>, <@&3> in<#4> <:party_1:99> <@x> <:a:b>", &Plain), "hi in party 1 x a b");
        assert_eq!(search_text("a ![g](https://a.example/g#gif) b"), "a   b");
        assert_eq!(
            search_text("poll:v1:{\"q\":\"Where?\",\"o\":[{\"t\":\"Park\"},null,{\"t\":3},{\"t\":\"Beach\"}]}"),
            "Where?\nPark\nBeach"
        );
    }

    fn found(content: &str, text: &str) -> bool {
        let words = indexed_words(text, &Plain);
        Matcher::new(content, &Plain).matches(&Entry {
            sender: "1",
            time: 5.0,
            text,
            words: &words,
            has: search_has(text),
        })
    }

    #[test]
    fn matches_words_phrases_and_emoji() {
        let text = "plain words, with crème 🎉";
        for yes in
            ["", "pla", "wor plain", "\"plain words\"", "CRÈME", "🎉", "\"words with\" cre", "\"plain", "\"\" plain"]
        {
            assert!(found(yes, text), "{yes}");
        }
        for no in ["ain", "\"plain wor\"", "\"words plain\"", "🎈", "plain nothing"] {
            assert!(!found(no, text), "{no}");
        }
    }

    #[test]
    fn finds_entries_where_they_lie() {
        let one = r#"{"i":1,"s":1,"t":10,"p":"caf\u00e9 \ud83c","n":"cafe","h":0}"#;
        let two = r#"{"i":2,"s":2,"t":20.5,"p":"hi <@1> café","n":"hi cafe","h":4,"u":1}"#;
        let segment = format!("[{one},{two}]");
        let get = |m: &Matcher| -> Vec<String> {
            let at = m.scan(segment.as_bytes()).unwrap();
            at.chunks(2).map(|r| segment[r[0] as usize..r[1] as usize].to_owned()).collect()
        };
        let mut m = Matcher::new("cafe", &Plain);
        assert_eq!(get(&m), [one, two]);
        m.authors = vec!["2".into()];
        assert_eq!(get(&m), [two]);
        m.before = Some(20.5);
        assert!(get(&m).is_empty());
        m.before = None;
        m.after = Some(20.5);
        m.has = FILE;
        m.mention("1");
        assert_eq!(get(&m), [two]);
        m.mention("3");
        assert!(get(&m).is_empty());
        assert_eq!(Matcher::default().scan(b"[]"), Some(vec![]));
        assert_eq!(Matcher::default().scan(b"[{}"), None);
        assert_eq!(Matcher::default().scan(b"{}"), None);
    }

    #[test]
    fn splits_what_is_typed() {
        let keys = keys();
        let split = |q| split_query(q, &keys);
        assert_eq!(
            split("pizza  FROM:\"Al Smith\" has: in:#a\tnow \"x  y\""),
            ("pizza now \"x y\"".into(), vec![("from", "Al Smith".into()), ("in", "#a".into())])
        );
        assert_eq!(split("xfrom:al é:from:a"), ("xfrom:al é:from:a".into(), vec![]));
        assert_eq!(split("from:\"open end"), ("".into(), vec![("from", "open end".into())]));
        // Straight after a quoted value isn't a new word.
        assert_eq!(split("from:\"a\"in:b"), ("in:b".into(), vec![("from", "a".into())]));
    }

    #[test]
    fn knows_what_is_being_typed() {
        let keys = keys();
        let context = |t| search_context(t, &keys);
        assert_eq!(context("🎉 From:\"Al"), Some((Context::Value("from", "Al"), 3)));
        assert_eq!(context("pizza M"), Some((Context::Keys("m".into()), 6)));
        assert_eq!(context("  "), Some((Context::Keys("".into()), 2)));
        assert_eq!(context("pizza "), None);
        assert_eq!(context("pizza"), None);
        assert_eq!(quote_value("a \"b\""), "\"a b\"");
        assert_eq!(quote_value("ab"), "ab");
    }
}
