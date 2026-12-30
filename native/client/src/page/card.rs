//! What a page says about itself, for a preview of it (`utils/pageEmbed.js`): its OpenGraph or Twitter card. Pages are anybody's, so
//! all of this takes time by how long one is, whatever's in it.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use url::Url;

use super::Page;
use crate::editor::words::is_space;
use crate::encryption::{Embed, Kind, Media};

const PICTURES: [&str; 6] =
    ["image/png", "image/jpeg", "image/gif", "image/webp", "image/avif", "image/bmp"];
const VIDEOS: [&str; 4] = ["video/mp4", "video/webm", "video/quicktime", "video/ogg"];
/// Longer than any real one, in UTF-16 units.
const LONGEST_TAG: usize = 8192;
const LONGEST_TITLE: usize = 4096;

const NAMED: [(&str, char); 16] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("hellip", '…'),
    ("mdash", '—'),
    ("ndash", '–'),
    ("rsquo", '’'),
    ("lsquo", '‘'),
    ("rdquo", '”'),
    ("ldquo", '“'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
];

fn pattern(pattern: &str) -> Regex {
    Regex::new(pattern).expect("it's a pattern")
}

fn decoded(text: &str) -> String {
    static CODE: LazyLock<Regex> =
        LazyLock::new(|| pattern("&(?:#[xX]([0-9a-fA-F]+)|#([0-9]+)|([a-zA-Z]+));"));
    let letter = |found: &Captures| {
        let number = |at: usize, base| {
            let code = u32::from_str_radix(found.get(at)?.as_str(), base).ok()?;
            let is_one = (1..=0x10_ffff).contains(&code);
            // Half of one can't be written here.
            is_one.then(|| char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER))
        };
        let named = || {
            let name = found.get(3)?.as_str().to_ascii_lowercase();
            NAMED.iter().find(|(one, _)| *one == name).map(|(_, letter)| *letter)
        };
        let letter = number(1, 16).or_else(|| number(2, 10)).or_else(named);
        letter.map_or_else(|| found[0].to_owned(), String::from)
    };
    CODE.replace_all(text, letter).into_owned()
}

/// On one line, and no longer than `most`, counted as JavaScript does.
fn clean(text: Option<&str>, most: usize) -> Option<String> {
    let text = decoded(text?);
    let words: Vec<_> = text.split(is_space).filter(|word| !word.is_empty()).collect();
    let text = words.join(" ");
    if text.encode_utf16().count() <= most {
        return (!text.is_empty()).then_some(text);
    }
    let mut length = 0;
    let fits = |letter: &char| {
        length += letter.len_utf16();
        length < most
    };
    let start: String = text.chars().take_while(fits).collect();
    Some(format!("{}…", start.trim_end_matches(is_space)))
}

/// What a tag says, by its names in small letters. Of two alike, the last.
fn attributes(tag: &str) -> HashMap<String, &str> {
    static ONE: LazyLock<Regex> = LazyLock::new(|| {
        // JavaScript's spaces.
        let space = r"[[\s--\x{85}]\x{feff}]";
        pattern(&format!(
            r#"([0-9A-Za-z_:-]+){space}*={space}*(?:"([^"]*)"|'([^']*)'|((?:[^\s\x{{feff}}"'>]|\x{{85}})+))"#
        ))
    });
    let value = |found: &Captures<'_>| {
        let value = (2..=4).find_map(|at| found.get(at))?;
        Some((found[1].to_ascii_lowercase(), value.range()))
    };
    ONE.captures_iter(tag).filter_map(|it| value(&it)).map(|(name, at)| (name, &tag[at])).collect()
}

/// A page's, or one beside it.
fn address(link: Option<&str>, page: &Url) -> Option<String> {
    let link = link.filter(|link| !link.is_empty())?;
    let url = page.join(&decoded(link.trim_matches(is_space))).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

/// The number it starts with, if it can be a picture's size.
fn size(value: Option<&&str>) -> Option<u32> {
    let value = value?.trim_start_matches(is_space);
    let value = value.strip_prefix('+').unwrap_or(value);
    let end = value.find(|c: char| !c.is_ascii_digit()).unwrap_or(value.len());
    value[..end].parse().ok().filter(|size| (1..100_000).contains(size))
}

/// `#rgb` or `#rrggbb`.
fn colour(value: Option<&&str>) -> Option<u32> {
    let hex = value?.trim_matches(is_space).strip_prefix('#')?;
    if !hex.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 => u32::from_str_radix(&hex.chars().flat_map(|digit| [digit; 2]).collect::<String>(), 16),
        6 => u32::from_str_radix(hex, 16),
        _ => return None,
    }
    .ok()
}

fn is_longer(text: &str, most: usize) -> bool {
    text.encode_utf16().nth(most).is_some()
}

/// `lower`: the same in small letters, to look in.
fn tags<'a>(head: &'a str, lower: &'a str) -> impl Iterator<Item = &'a str> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let start = at + lower[at..].find("<meta")?;
            // Without one, no later one ends either.
            let end = start + lower[start..].find('>')?;
            at = end + 1;
            let is_one = lower[start + "<meta".len()..].starts_with(is_space);
            if is_one && !is_longer(&head[start..end], LONGEST_TAG) {
                return Some(&head[start..at]);
            }
        }
    })
}

fn title<'a>(head: &'a str, lower: &str) -> Option<&'a str> {
    const TAG: &str = "<title";
    let mut start = lower.find(TAG)?;
    // Not `<titlebar>`.
    while !lower[start + TAG.len()..].starts_with(|c| is_space(c) || c == '>') {
        let next = start + TAG.len();
        start = next + lower[next..].find(TAG)?;
    }
    let open = start + lower[start..].find('>')?;
    let close = open + lower[open..].find("</title>")?;
    let title = &head[open + 1..close];
    // With the sign before it.
    (!is_longer(title, LONGEST_TITLE - 1)).then_some(title)
}

/// None when it says nothing that's worth showing. `page`: where it was found, which can be elsewhere than `link`.
fn of_page(html: &str, link: &str, page: &Url) -> Option<Embed> {
    let lower = html.to_ascii_lowercase();
    let is_body = |at: &usize| lower[at + "<body".len()..].starts_with(|c| is_space(c) || c == '>');
    let end = lower.match_indices("<body").map(|(at, _)| at).find(is_body).unwrap_or(html.len());
    let (head, lower) = (&html[..end], &lower[..end]);
    let mut says: HashMap<String, &str> = HashMap::new();
    for tag in tags(head, lower) {
        let tag = attributes(tag);
        let name = ["property", "name", "itemprop"].iter().find_map(|name| tag.get(*name));
        let name = name.map(|name| name.to_lowercase()).filter(|name| !name.is_empty());
        if let (Some(name), Some(content)) = (name, tag.get("content")) {
            says.entry(name).or_insert(content);
        }
    }
    let first = |names: &[&str]| names.iter().find_map(|name| says.get(*name).copied());
    let title = first(&["og:title", "twitter:title"]).or_else(|| self::title(head, lower));
    let title = clean(title, 256);
    let description = first(&["og:description", "twitter:description", "description"]);
    let description = clean(description, 350);
    let picture = first(&[
        "og:image:secure_url",
        "og:image",
        "og:image:url",
        "twitter:image",
        "twitter:image:src",
    ]);
    let media = |url, kind: &str| {
        let size = |side: &str| size(says.get(&format!("{kind}:{side}")));
        Media { url, width: size("width"), height: size("height") }
    };
    let picture = address(picture, page).map(|url| media(url, "og:image"));
    let is_video =
        says.get("og:video:type").is_some_and(|kind| VIDEOS.contains(&&*kind.to_ascii_lowercase()));
    let video = first(&["og:video:secure_url", "og:video:url", "og:video"]);
    let video = address(video.filter(|_| is_video), page).map(|url| media(url, "og:video"));
    if title.is_none() && description.is_none() && picture.is_none() {
        return None;
    }
    let is_article = says.get("og:type").is_some_and(|kind| kind.starts_with("article"));
    let is_large = video.is_some()
        || says.get("twitter:card").is_some_and(|card| *card == "summary_large_image");
    let (image, thumbnail) = if is_large { (picture, None) } else { (None, picture) };
    Some(Embed {
        kind: match () {
            () if video.is_some() => Kind::Video,
            () if is_article => Kind::Article,
            () => Kind::Link,
        },
        url: link.into(),
        title,
        description,
        colour: colour(says.get("theme-color")),
        site: clean(first(&["og:site_name", "application-name"]), 256),
        image,
        thumbnail,
        video,
    })
}

/// What's shown for `link`, which led to this.
pub fn card(page: &Page, link: &str) -> Option<Embed> {
    let file = Media { url: page.url.to_string(), width: None, height: None };
    let only = |kind, thumbnail, video| Embed {
        kind,
        url: link.into(),
        title: None,
        description: None,
        colour: None,
        site: None,
        image: None,
        thumbnail,
        video,
    };
    if PICTURES.contains(&&*page.kind) {
        return Some(only(Kind::Image, Some(file), None));
    }
    if VIDEOS.contains(&&*page.kind) {
        return Some(only(Kind::Video, None, Some(file)));
    }
    of_page(page.html.as_deref()?, link, &page.url)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use serde_json::Value;

    use super::*;

    #[test]
    fn they_say_what_they_say_in_todays_app() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../../../vectors/data/pages.json")).unwrap();
        for case in &cases {
            let text = |name: &str| case[name].as_str().map(String::from);
            let page = Page {
                url: Url::parse(&text("url").unwrap()).unwrap(),
                kind: text("contentType").unwrap(),
                html: text("html"),
            };
            let ours = card(&page, &text("link").unwrap()).map(|embed| embed.json());
            let ours = ours.map_or(Value::Null, |json| serde_json::from_str(&json).unwrap());
            assert_eq!(ours, case["embed"], "{:?}", page.html);
        }
        assert!(cases.len() > 60);
    }

    #[test]
    fn a_page_made_to_be_slow_isnt() {
        const LONG: usize = 1024 * 1024;
        let and = "&a".repeat(LONG / 2);
        for html in [
            "<meta ".repeat(LONG / 6),
            "<title>".repeat(LONG / 7),
            "<titles".repeat(LONG / 7),
            "<body".repeat(LONG / 5),
            format!("<meta {}>", "a".repeat(LONG)),
            format!("<meta {}>", "a=".repeat(4000)).repeat(LONG / 8000),
            format!("<title>{and}</title>"),
            format!("<meta name=\"description\" content=\"{and}\">"),
        ] {
            let since = Instant::now();
            let url = Url::parse("https://x.test/").unwrap();
            let _ =
                card(&Page { url, kind: "text/html".into(), html: Some(html) }, "https://x.test/");
            assert!(since.elapsed() < Duration::from_secs(5), "{:?}", since.elapsed());
        }
    }
}
