// Taking tracking parameters out of links (Settings → Privacy → Remove tracking from pasted
// links; client/src/services/linkRules.js decides which rules and when). Ported from
// client/src/utils/linkCleaner.js, which is now a thin wrapper over this.
//
// Rules come from the server's copy of AdGuard's URL Tracking filter (server/linkRules.js,
// which writes this format) and our own list (linkRulesBuiltIn.js). A rule is
// { p, h?, x?, u?, e? }:
// - `p`: the parameter: its name, `/regex/` or `/regex/i` (tested against `name=value`), or
//   `*` for every one;
// - `h`: only on these hosts and their subdomains (`google.*` is google with any ending);
//   `x`: not on these;
// - `u`: only on links matching this regex (case-insensitive);
// - `e`: an exception: parameters it matches are kept, whatever the other rules say.
// Only what's removed changes: the rest of the link keeps its exact text (encoding, order,
// `#fragment`), and a link with nothing to remove is left exactly as it was.
//
// The rules' regexes are the list's JavaScript regexes (lookarounds and all), so they run in
// the page's own RegExp rather than Rust's `regex` crate, whose syntax differs; links are read
// by the page's own URL too, as before (the `url` crate would add 300 KB of Unicode tables, and
// could differ on what a host is). Everything else is plain Rust (and tested with `cargo test`,
// where the `url` crate stands in).

use std::borrow::Cow;

/// What the page provides: a regex that tests a string, as a JavaScript RegExp's `test` does,
/// and reading a link as `new URL` does. In the app they are a real `RegExp` and `URL`;
/// `cargo test` uses stand-ins.
pub trait Pattern {
    fn test(&self, text: &str) -> bool;
    fn parse_url(text: &str) -> Option<ParsedUrl>;
}

/// The parts of `new URL(text)` used here (None when it throws).
pub struct ParsedUrl {
    /// `protocol`, such as `https:`.
    pub protocol: String,
    pub hostname: String,
    pub href: String,
}

pub enum Param<P> {
    Any,
    Name(String),
    Regex(P),
}

pub struct Rule<P> {
    pub exception: bool,
    pub param: Param<P>,
    pub hosts: Option<Vec<String>>,
    pub excluded: Option<Vec<String>>,
    pub url: Option<P>,
}

pub struct Rules<P> {
    pub remove: Vec<Rule<P>>,
    pub keep: Vec<Rule<P>>,
}

impl<P> Default for Rules<P> {
    fn default() -> Self {
        Rules { remove: Vec::new(), keep: Vec::new() }
    }
}

struct Link<'a> {
    host: &'a str,
    href: &'a str,
}

impl<P: Pattern> Param<P> {
    fn matches(&self, name: &str, value: &str) -> bool {
        match self {
            Param::Any => true,
            Param::Name(p) => p == name,
            Param::Regex(re) => re.test(&format!("{name}={value}")),
        }
    }
}

impl<P: Pattern> Rule<P> {
    fn applies_to(&self, link: &Link) -> bool {
        if let Some(hosts) = &self.hosts {
            if !hosts.iter().any(|d| host_matches(link.host, d)) {
                return false;
            }
        }
        if let Some(excluded) = &self.excluded {
            if excluded.iter().any(|d| host_matches(link.host, d)) {
                return false;
            }
        }
        self.url.as_ref().is_none_or(|re| re.test(link.href))
    }
}

/// Whether `host` is `domain` or one of its subdomains. `base.*` is `base` with an ending of
/// one or two labels (com, co.uk...), with any subdomains before.
pub fn host_matches(host: &str, domain: &str) -> bool {
    if let Some(base) = domain.strip_suffix(".*") {
        let labels: Vec<&str> = host.split('.').collect();
        let mut ending = 1;
        while ending <= 2 && ending < labels.len() {
            let rest = labels[..labels.len() - ending].join(".");
            if rest == base || rest.ends_with(&format!(".{base}")) {
                return true;
            }
            ending += 1;
        }
        return false;
    }
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// How a rule's `p` reads: `*`, a `/regex/` (with `i` or no flags), or a name. Follows the
/// JavaScript `/^\/(.+)\/(i?)$/`: the longest pattern wins (so `/a/i/` is `a/i` without
/// flags), and `.` doesn't match line breaks, so a pattern holding one is a name.
pub enum ParamSpec<'a> {
    Any,
    Regex { source: &'a str, flags: &'a str },
    Name(&'a str),
}

pub fn parse_param(p: &str) -> ParamSpec<'_> {
    if p == "*" {
        return ParamSpec::Any;
    }
    let is_line_break = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    if let Some(rest) = p.strip_prefix('/') {
        for (suffix, flags) in [("/", ""), ("/i", "i")] {
            if let Some(source) = rest.strip_suffix(suffix) {
                if !source.is_empty() && !source.contains(is_line_break) {
                    return ParamSpec::Regex { source, flags };
                }
            }
        }
    }
    ParamSpec::Name(p)
}

/// `decodeURIComponent(text.replace(/\+/g, ' '))`, or the text as it was when that throws (a
/// `%` without two hex digits after it, or bytes that aren't UTF-8).
pub fn decode(text: &str) -> Cow<'_, str> {
    if !text.contains(['%', '+']) {
        return Cow::Borrowed(text);
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                let hex = |b: u8| (b as char).to_digit(16);
                match (bytes.get(i + 1).and_then(|&b| hex(b)), bytes.get(i + 2).and_then(|&b| hex(b))) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        i += 3;
                    }
                    _ => return Cow::Borrowed(text),
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    match String::from_utf8(out) {
        Ok(decoded) => Cow::Owned(decoded),
        Err(_) => Cow::Borrowed(text),
    }
}

/// The link without its tracking parameters (unchanged if it has none, or isn't a link).
pub fn clean_link<'a, P: Pattern>(text: &'a str, rules: &Rules<P>) -> Cow<'a, str> {
    let Some(parsed) = P::parse_url(text) else {
        return Cow::Borrowed(text);
    };
    if !matches!(parsed.protocol.as_str(), "http:" | "https:") {
        return Cow::Borrowed(text);
    }
    let before_hash = text.find('#').map_or(text, |hash| &text[..hash]);
    let fragment = &text[before_hash.len()..];
    let Some(question) = before_hash.find('?') else {
        return Cow::Borrowed(text);
    };
    let host = parsed.hostname.to_lowercase();
    let link = Link { host: &host, href: &parsed.href };
    let remove: Vec<&Rule<P>> = rules.remove.iter().filter(|rule| rule.applies_to(&link)).collect();
    if remove.is_empty() {
        return Cow::Borrowed(text);
    }
    let keep: Vec<&Rule<P>> = rules.keep.iter().filter(|rule| rule.applies_to(&link)).collect();
    let parts: Vec<&str> = before_hash[question + 1..].split('&').filter(|part| !part.is_empty()).collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let (name, value) = (decode(name), decode(value));
            !remove.iter().any(|rule| rule.param.matches(&name, &value))
                || keep.iter().any(|rule| rule.param.matches(&name, &value))
        })
        .collect();
    if kept.len() == parts.len() {
        return Cow::Borrowed(text);
    }
    let base = &before_hash[..question];
    let query = if kept.is_empty() { String::new() } else { format!("?{}", kept.join("&")) };
    Cow::Owned(format!("{base}{query}{fragment}"))
}

/// JavaScript's `\s`: its white space and line terminators (not Rust's `is_whitespace`, which
/// adds U+0085 and leaves out U+FEFF).
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// Where the link starting at `at` ends (`/https?:\/\/[^\s<>"'`|]+/i`), if one starts there.
fn link_at(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at..];
    let scheme = ["https://", "http://"]
        .into_iter()
        .find(|scheme| rest.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)))?;
    let after = &rest[scheme.len()..];
    let length =
        after.find(|c: char| is_js_space(c) || matches!(c, '<' | '>' | '"' | '\'' | '`' | '|')).unwrap_or(after.len());
    (length > 0).then(|| at + scheme.len() + length)
}

fn is_trailing(c: char) -> bool {
    matches!(c, '.' | ',' | '!' | '?' | ':' | ';' | '*' | '_' | '~')
}

fn clean_links_in_plain<P: Pattern>(text: &str, rules: &Rules<P>, out: &mut String) {
    let mut at = 0;
    let mut copied = 0;
    while at < text.len() {
        let Some(end) = link_at(text, at) else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
            continue;
        };
        // Punctuation after a link (and a closing bracket it didn't open) isn't part of it, as
        // in utils/linkPreviews.js linksIn.
        let matched = &text[at..end];
        let mut link = matched.trim_end_matches(is_trailing);
        while link.ends_with(')') && link.matches('(').count() < link.matches(')').count() {
            link = link[..link.len() - 1].trim_end_matches(is_trailing);
        }
        out.push_str(&text[copied..at]);
        out.push_str(&clean_link(link, rules));
        out.push_str(&matched[link.len()..]);
        copied = end;
        at = end;
    }
    out.push_str(&text[copied..]);
}

/// Where the code starting at `at` ends (```` ```blocks``` ```` or `` `spans` ``, as
/// `/```[\s\S]*?```|`[^`\n]*`/`), if some starts there.
fn code_at(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at..];
    if let Some(inside) = rest.strip_prefix("```") {
        if let Some(close) = inside.find("```") {
            return Some(at + 3 + close + 3);
        }
    }
    let inside = rest.strip_prefix('`')?;
    let close = inside.find(['`', '\n'])?;
    (inside.as_bytes()[close] == b'`').then(|| at + 1 + close + 1)
}

/// The text with every link in it cleaned, but those in code: a command or an example may need
/// its parameters.
pub fn clean_links_in_text<'a, P: Pattern>(text: &'a str, rules: &Rules<P>) -> Cow<'a, str> {
    if link_anywhere(text).is_none() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut plain = 0;
    let mut at = 0;
    while let Some(tick) = text[at..].find('`').map(|i| at + i) {
        match code_at(text, tick) {
            Some(end) => {
                clean_links_in_plain(&text[plain..tick], rules, &mut out);
                out.push_str(&text[tick..end]);
                plain = end;
                at = end;
            }
            None => at = tick + 1,
        }
    }
    clean_links_in_plain(&text[plain..], rules, &mut out);
    Cow::Owned(out)
}

fn link_anywhere(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    lower.find("http://").or_else(|| lower.find("https://"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Stand-ins for the RegExps the app uses: a prefix, or anything containing a string.
    enum Fake {
        Prefix(&'static str),
        Contains(&'static str),
    }
    impl Pattern for Fake {
        fn test(&self, text: &str) -> bool {
            match self {
                Fake::Prefix(p) => text.starts_with(p),
                Fake::Contains(p) => text.contains(p),
            }
        }
        fn parse_url(text: &str) -> Option<ParsedUrl> {
            let url = url::Url::parse(text).ok()?;
            Some(ParsedUrl {
                protocol: format!("{}:", url.scheme()),
                hostname: url.host_str().unwrap_or("").to_owned(),
                href: url.as_str().to_owned(),
            })
        }
    }

    fn name(p: &str) -> Rule<Fake> {
        Rule { exception: false, param: Param::Name(p.into()), hosts: None, excluded: None, url: None }
    }

    fn on(hosts: &[&str], rule: Rule<Fake>) -> Rule<Fake> {
        Rule { hosts: Some(hosts.iter().map(|h| h.to_string()).collect()), ..rule }
    }

    fn built_in() -> Rules<Fake> {
        Rules {
            remove: vec![
                Rule { param: Param::Regex(Fake::Prefix("utm_")), ..name("") },
                name("fbclid"),
                name("gclid"),
                on(&["x.com"], name("s")),
                on(&["x.com"], name("a")),
                on(&["youtube.com", "youtu.be"], name("si")),
                on(&["youtube.com", "youtu.be"], name("pp")),
            ],
            keep: vec![on(&["youtube.com", "youtu.be"], Rule { exception: true, ..name("t") })],
        }
    }

    #[test]
    fn takes_out_tracking_and_keeps_what_the_link_needs() {
        let rules = built_in();
        assert_eq!(clean_link("https://x.com/a/status/1?a=lnR&s=20", &rules), "https://x.com/a/status/1");
        assert_eq!(clean_link("https://youtu.be/abc?si=XYZ&t=90", &rules), "https://youtu.be/abc?t=90");
        assert_eq!(
            clean_link("https://example.com/a?id=5&utm_source=news&fbclid=1#part", &rules),
            "https://example.com/a?id=5#part"
        );
        assert_eq!(clean_link("https://a.test/?utm_x=1", &rules), "https://a.test/");
    }

    #[test]
    fn leaves_alone_what_it_has_nothing_to_take_out_of() {
        let rules = built_in();
        for link in [
            "https://example.com/a?b=%2F&c",
            "https://EXAMPLE.com/path?q=a+b",
            "https://example.com/no-query#utm_source=x",
            "not a link?utm_source=x",
            "ftp://a.test/?utm_source=x",
        ] {
            assert!(matches!(clean_link(link, &rules), Cow::Borrowed(same) if same == link));
        }
    }

    #[test]
    fn matches_hosts_with_wildcard_endings() {
        assert!(host_matches("www.google.co.uk", "google.*"));
        assert!(host_matches("google.com", "google.*"));
        assert!(!host_matches("notgoogle.com", "google.*"));
        assert!(!host_matches("google", "google.*"));
        assert!(host_matches("a.shop.test", "shop.test"));
        assert!(!host_matches("ashop.test", "shop.test"));
    }

    #[test]
    fn checks_hosts_exclusions_and_addresses() {
        let rules = Rules {
            remove: vec![
                Rule { excluded: Some(vec!["keep.shop.test".into()]), ..on(&["shop.test"], name("ref")) },
                Rule { param: Param::Any, url: Some(Fake::Contains("/out?")), ..name("") },
            ],
            keep: vec![],
        };
        assert_eq!(clean_link("https://www.shop.test/x?ref=1&a=2", &rules), "https://www.shop.test/x?a=2");
        assert_eq!(clean_link("https://keep.shop.test/x?ref=1", &rules), "https://keep.shop.test/x?ref=1");
        assert_eq!(clean_link("https://a.test/out?u=1&v=2#x", &rules), "https://a.test/out#x");
    }

    #[test]
    fn decodes_names_and_values_as_decode_uri_component() {
        assert_eq!(decode("a+b%2Fc"), "a b/c");
        assert_eq!(decode("%E2%9C%93"), "✓");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz+"), "%zz+");
        assert_eq!(decode("%C3"), "%C3");
        assert_eq!(decode("%ED%A0%80"), "%ED%A0%80"); // A lone surrogate isn't UTF-8.
    }

    #[test]
    fn reads_params_as_the_javascript_did() {
        assert!(matches!(parse_param("*"), ParamSpec::Any));
        assert!(matches!(parse_param("/^utm_/"), ParamSpec::Regex { source: "^utm_", flags: "" }));
        assert!(matches!(parse_param("/x/i"), ParamSpec::Regex { source: "x", flags: "i" }));
        assert!(matches!(parse_param("/a/i/"), ParamSpec::Regex { source: "a/i", flags: "" }));
        assert!(matches!(parse_param("//i"), ParamSpec::Name("//i")));
        assert!(matches!(parse_param("/a\nb/"), ParamSpec::Name(_)));
        assert!(matches!(parse_param("ref"), ParamSpec::Name("ref")));
    }

    #[test]
    fn cleans_every_link_but_those_in_code_keeping_punctuation() {
        let rules = built_in();
        let text = "see (https://a.test/?utm_source=x), https://b.test/?fbclid=1! and `https://c.test/?utm_source=x`\n```\ncurl https://d.test/?gclid=1\n```";
        assert_eq!(
            clean_links_in_text(text, &rules),
            "see (https://a.test/), https://b.test/! and `https://c.test/?utm_source=x`\n```\ncurl https://d.test/?gclid=1\n```"
        );
        assert_eq!(clean_links_in_text("HTTPS://b.test/?fbclid=1.", &rules), "HTTPS://b.test/.");
        assert_eq!(clean_links_in_text("(https://a.test/(x)?fbclid=1)", &rules), "(https://a.test/(x))");
        assert_eq!(clean_links_in_text("é https://a.test/?fbclid=1\u{feff}x", &rules), "é https://a.test/\u{feff}x");
        // An unclosed tick isn't code; two ticks then a newline aren't either.
        assert_eq!(clean_links_in_text("`a\nhttps://a.test/?fbclid=1`", &rules), "`a\nhttps://a.test/`");
        assert_eq!(clean_links_in_text("```x https://a.test/?fbclid=1", &rules), "```x https://a.test/");
    }

    #[test]
    fn gives_back_text_without_links_as_it_was() {
        let rules = built_in();
        assert!(matches!(clean_links_in_text("hello utm_source=x", &rules), Cow::Borrowed(_)));
    }
}
