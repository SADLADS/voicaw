// A strict JSON reader for message search (search.rs): polls and forwards in messages, and the
// device's stored segments, read where they lie. It accepts exactly what JSON.parse does,
// including `\ud800`-style halves of a character, which `serde_json` refuses (a message cut
// in the middle of an emoji would have hidden its whole segment); they read as U+FFFD.

use std::borrow::Cow;

#[derive(Debug, PartialEq)]
pub enum Value<'a> {
    /// null, true, false or a number, as written.
    Bare(&'a str),
    String(Cow<'a, str>),
    Array(Vec<Value<'a>>),
    Object(Vec<(Cow<'a, str>, Value<'a>)>),
}

impl<'a> Value<'a> {
    /// A field of an object (the last one, if it's there twice, as JSON.parse has it).
    pub fn get(&self, key: &str) -> Option<&Value<'a>> {
        match self {
            Value::Object(fields) => fields.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
}

// Deeper than anything the app writes; past it, text isn't taken for JSON rather than running
// out of stack.
const MAX_DEPTH: usize = 128;

pub struct Reader<'a> {
    text: &'a str,
    pub at: usize,
}

/// The whole of `text` as one value.
pub fn parse(text: &str) -> Option<Value<'_>> {
    let mut reader = Reader::new(text);
    let value = reader.value()?;
    reader.space();
    (reader.at == text.len()).then_some(value)
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Reader { text, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    pub fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    /// Steps over `byte` (and the space before it) if it's next.
    pub fn eat(&mut self, byte: u8) -> bool {
        self.space();
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    pub fn value(&mut self) -> Option<Value<'a>> {
        self.value_at(0)
    }

    /// `"key": value`
    pub fn field(&mut self) -> Option<(Cow<'a, str>, Value<'a>)> {
        self.field_at(0)
    }

    fn field_at(&mut self, depth: usize) -> Option<(Cow<'a, str>, Value<'a>)> {
        self.space();
        let key = self.string()?;
        if !self.eat(b':') {
            return None;
        }
        Some((key, self.value_at(depth)?))
    }

    fn value_at(&mut self, depth: usize) -> Option<Value<'a>> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.space();
        match self.peek()? {
            b'"' => self.string().map(Value::String),
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                if self.eat(b']') {
                    return Some(Value::Array(items));
                }
                loop {
                    items.push(self.value_at(depth + 1)?);
                    if self.eat(b']') {
                        return Some(Value::Array(items));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'{' => {
                self.at += 1;
                let mut fields = Vec::new();
                if self.eat(b'}') {
                    return Some(Value::Object(fields));
                }
                loop {
                    fields.push(self.field_at(depth + 1)?);
                    if self.eat(b'}') {
                        return Some(Value::Object(fields));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            _ => self.bare().map(Value::Bare),
        }
    }

    fn bare(&mut self) -> Option<&'a str> {
        let rest = &self.text[self.at..];
        let len = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')).count();
        let word = &rest[..len];
        if !matches!(word, "null" | "true" | "false") && !is_number(word) {
            return None;
        }
        self.at += len;
        Some(word)
    }

    fn string(&mut self) -> Option<Cow<'a, str>> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.at += 1;
        let bytes = self.text.as_bytes();
        let mut from = self.at;
        let mut owned: Option<String> = None;
        loop {
            self.at += bytes[self.at..].iter().position(|b| matches!(b, b'"' | b'\\' | 0..=0x1f))?;
            match bytes[self.at] {
                b'"' => {
                    let tail = &self.text[from..self.at];
                    self.at += 1;
                    return Some(match owned {
                        None => Cow::Borrowed(tail),
                        Some(mut s) => {
                            s.push_str(tail);
                            Cow::Owned(s)
                        }
                    });
                }
                b'\\' => {
                    let out = owned.get_or_insert_with(String::new);
                    out.push_str(&self.text[from..self.at]);
                    let escape = *bytes.get(self.at + 1)?;
                    self.at += 2;
                    out.push(match escape {
                        b'"' | b'\\' | b'/' => escape as char,
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode_escape()?,
                        _ => return None,
                    });
                    from = self.at;
                }
                _ => return None,
            }
        }
    }

    fn hex4(&self, at: usize) -> Option<u32> {
        let digits = self.text.as_bytes().get(at..at + 4)?;
        digits.iter().try_fold(0, |n, d| Some(n * 16 + (*d as char).to_digit(16)?))
    }

    // What follows `\u`, with the second half of a pair if it's there.
    fn unicode_escape(&mut self) -> Option<char> {
        let first = self.hex4(self.at)?;
        self.at += 4;
        if (0xd800..0xdc00).contains(&first) && self.text.as_bytes()[self.at..].starts_with(b"\\u") {
            if let Some(second @ 0xdc00..=0xdfff) = self.hex4(self.at + 2) {
                self.at += 6;
                return char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00));
            }
        }
        Some(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER))
    }
}

fn is_number(word: &str) -> bool {
    fn digits(s: &str) -> (&str, &str) {
        s.split_at(s.bytes().take_while(u8::is_ascii_digit).count())
    }
    let (whole, mut rest) = digits(word.strip_prefix('-').unwrap_or(word));
    if whole.is_empty() || (whole.len() > 1 && whole.starts_with('0')) {
        return false;
    }
    if let Some(after) = rest.strip_prefix('.') {
        let (fraction, after) = digits(after);
        if fraction.is_empty() {
            return false;
        }
        rest = after;
    }
    if let Some(after) = rest.strip_prefix(['e', 'E']) {
        let (exponent, after) = digits(after.strip_prefix(['+', '-']).unwrap_or(after));
        return !exponent.is_empty() && after.is_empty();
    }
    rest.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_json_parse_does() {
        let v = parse(r#" {"q":"Wh\u0065re?\n","o":[{"t":"Park"},null,-1.5e+3], "q":"last"} "#).unwrap();
        assert_eq!(v.get("q").unwrap().as_str(), Some("last"));
        let Value::Array(o) = v.get("o").unwrap() else { panic!() };
        assert_eq!(o[0].get("t").unwrap().as_str(), Some("Park"));
        assert_eq!(o[2], Value::Bare("-1.5e+3"));
        assert_eq!(parse(r#""\ud83c\udf89 \ud83c""#), Some(Value::String("🎉 \u{fffd}".into())));
        assert_eq!(parse(r#""\ud83c\u0041""#), Some(Value::String("\u{fffd}A".into())));
    }

    #[test]
    fn refuses_the_rest() {
        for bad in [
            "",
            "{",
            "{broken",
            "[1,]",
            "{\"a\":1,}",
            "01",
            "1.",
            ".5",
            "+1",
            "1e",
            "nul",
            "\"a",
            "\"\n\"",
            "\"\\x\"",
            "\"\\u12\"",
            "[1] 2",
            "{a:1}",
            "'a'",
            "NaN",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(parse(&"[".repeat(100_000)), None);
    }
}
