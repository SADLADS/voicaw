//! JSON inside what's encrypted or signed, read exactly as `JSON.parse` does: if this app and today's took
//! the same record differently, somebody could make a group that only one of them can open.

pub(super) use voicaw_core::json::{Value, parse};

use super::{Refused, Result};

/// The fields of something from another device.
pub(super) trait Fields {
    fn text(&self, name: &str) -> Result<&str>;
    fn whole(&self, name: &str) -> Result<i64>;
    /// A number, or null. One that's missing isn't null.
    fn whole_or_null(&self, name: &str) -> Result<Option<i64>>;
    fn is_null(&self, name: &str) -> bool;
}

impl Fields for Value<'_> {
    fn text(&self, name: &str) -> Result<&str> {
        self.get(name).and_then(Value::as_str).ok_or(Refused)
    }

    fn whole(&self, name: &str) -> Result<i64> {
        self.get(name).and_then(whole).ok_or(Refused)
    }

    fn whole_or_null(&self, name: &str) -> Result<Option<i64>> {
        if self.is_null(name) { Ok(None) } else { self.whole(name).map(Some) }
    }

    fn is_null(&self, name: &str) -> bool {
        matches!(self.get(name), Some(Value::Bare("null")))
    }
}

/// `Number.isSafeInteger`.
pub(super) fn whole(value: &Value) -> Option<i64> {
    const MOST: f64 = 9_007_199_254_740_991.;
    let Value::Bare(number) = value else { return None };
    // null, true and false aren't numbers here either.
    let number: f64 = number.parse().ok()?;
    (number.fract() == 0. && number.abs() <= MOST).then_some(number as i64)
}

/// Text as JSON has it, with its quotes.
pub(super) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\0'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(super) fn or_null(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "null".into(), |value| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_text_as_javascript_has_them() {
        let read = |text| whole(&parse(text).unwrap());
        assert_eq!((read("12"), read("-3.0"), read("1e3")), (Some(12), Some(-3), Some(1000)));
        assert_eq!((read("1.5"), read("9007199254740992"), read("null")), (None, None, None));
        assert_eq!(quoted("a\"\\\n\u{1}é"), "\"a\\\"\\\\\\n\\u0001é\"");
    }
}
