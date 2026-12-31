//! Pictures and titles of a message's links, which its sender's app fetched and encrypted beside it. What comes
//! from others is checked again: only for links that are in the message, and only what may be shown.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use regex::Regex;
use sha2::{Digest, Sha256};
use url::Url;

use super::json::{Value, parse, quoted, whole};
use super::{encode, is_space};

const MOST_LINKS: usize = 5;
/// The server takes no more.
const MOST_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Kind {
    Link,
    Article,
    Video,
    Image,
    /// A GIF site's page. Only a server says so.
    Gif,
}

const KINDS: [(Kind, &str); 4] = [
    (Kind::Link, "link"),
    (Kind::Article, "article"),
    (Kind::Video, "video"),
    (Kind::Image, "image"),
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Media {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Embed {
    pub kind: Kind,
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Red, green and blue.
    pub colour: Option<u32>,
    pub site: Option<String>,
    pub image: Option<Media>,
    pub thumbnail: Option<Media>,
    pub video: Option<Media>,
}

/// The links of a message that get a preview: not those in code, spoilers, pictures or between < and >.
pub fn links_in(text: &str) -> Vec<String> {
    static HIDDEN: LazyLock<[Regex; 5]> = LazyLock::new(|| {
        [
            r"(?s)```.*?```",
            r"`[^`\n]*`",
            r"(?s)\|\|.*?\|\|",
            r"!\[[^\]]*\]\([^)]*\)",
            r"(?i)<https?://[\x{85}[^\s\x{feff}>]]*>",
        ]
        .map(|pattern| Regex::new(pattern).expect("it's a pattern"))
    });
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)https?://[\x{85}[^\s\x{feff}<>"'`|]]+"#).expect("it's a pattern")
    });
    if !text.contains("://") {
        return Vec::new();
    }
    let shown = HIDDEN
        .iter()
        .fold(text.to_owned(), |text, hidden| hidden.replace_all(&text, " ").into_owned());
    let mut links = Vec::new();
    for link in LINK.find_iter(&shown) {
        let ends =
            |link: &str| link.trim_end_matches(['.', ',', '!', '?', ':', ';', '*', '_', '~']).len();
        let mut link = &link.as_str()[..ends(link.as_str())];
        // A bracket that was open before it.
        while link.ends_with(')') && link.matches('(').count() < link.matches(')').count() {
            link = &link[..link.len() - 1];
            link = &link[..ends(link)];
        }
        let Ok(link) = Url::parse(link) else { continue };
        let link = String::from(link);
        if !links.contains(&link) {
            links.push(link);
        }
        if links.len() == MOST_LINKS {
            break;
        }
    }
    links
}

fn hash(content: &str) -> String {
    encode(&Sha256::digest(content))
}

/// As many as fit. `content`: the message they're for, as it's stored.
pub(super) fn written(embeds: &[Embed], content: &str) -> Option<String> {
    let embeds: Vec<String> = embeds.iter().take(MOST_LINKS).map(Embed::json).collect();
    let hash = hash(content);
    (1..=embeds.len()).rev().find_map(|count| {
        let json =
            format!(r#"{{"v":1,"content":"{hash}","embeds":[{}]}}"#, embeds[..count].join(","));
        (json.len() <= MOST_BYTES).then_some(json)
    })
}

/// What others see of them.
pub(crate) fn as_read(embeds: &[Embed], content: &str, shown: &str) -> Vec<Embed> {
    written(embeds, content).map(|json| read(&json, content, shown)).unwrap_or_default()
}

/// None at all if they're for another message.
pub(super) fn read(json: &str, content: &str, shown: &str) -> Vec<Embed> {
    let Some(json) = parse(json) else { return Vec::new() };
    let is_ours = json.get("v").and_then(whole) == Some(1)
        && json.get("content").and_then(Value::as_str) == Some(&hash(content));
    let Some(Value::Array(all)) = json.get("embeds").filter(|_| is_ours) else { return Vec::new() };
    let links = links_in(shown);
    let mut embeds: Vec<Embed> = Vec::new();
    for embed in all.iter().take(MOST_LINKS).filter_map(Embed::checked) {
        if links.contains(&embed.url) && !embeds.iter().any(|other| other.url == embed.url) {
            embeds.push(embed);
        }
    }
    embeds
}

/// Those that a server made itself, where it reads along.
pub(crate) fn from_server(all: &[serde_json::Value]) -> Vec<Embed> {
    let read = |embed: &serde_json::Value| {
        let json = embed.to_string();
        let value = parse(&json)?;
        let is_gif = value.get("type").and_then(Value::as_str) == Some("gifv");
        Embed::of_kind(if is_gif { Kind::Gif } else { Embed::kind(&value)? }, &value)
    };
    all.iter().take(MOST_LINKS).filter_map(read).collect()
}

fn web_address(value: Option<&Value>) -> Option<String> {
    let url = Url::parse(value?.as_str()?).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

/// No longer than `most`, counted as JavaScript does.
fn short(value: Option<&Value>, most: usize) -> Option<String> {
    let text = value?.as_str()?;
    if text.trim_matches(is_space).is_empty() {
        return None;
    }
    let mut length = 0;
    let fits = |c: &char| {
        length += c.len_utf16();
        length <= most
    };
    Some(text.chars().take_while(fits).collect())
}

impl Media {
    fn checked(value: Option<&Value>) -> Option<Self> {
        let value = value?;
        let size = |name| {
            let size = whole(value.get(name)?)?;
            u32::try_from(size).ok().filter(|size| (1..100_000).contains(size))
        };
        let url = web_address(value.get("url"))?;
        Some(Self { url, width: size("width"), height: size("height") })
    }

    fn json(&self) -> String {
        let size = |name: &str, size: Option<u32>| {
            size.map_or_else(String::new, |size| format!(r#","{name}":{size}"#))
        };
        let (width, height) = (size("width", self.width), size("height", self.height));
        format!(r#"{{"url":{}{width}{height}}}"#, quoted(&self.url))
    }
}

impl Embed {
    /// Only what may be shown. None if there's nothing.
    fn checked(value: &Value) -> Option<Self> {
        Self::of_kind(Self::kind(value)?, value)
    }

    fn kind(value: &Value) -> Option<Kind> {
        let kind = value.get("type")?.as_str()?;
        Some(KINDS.iter().find(|(_, name)| *name == kind)?.0)
    }

    fn of_kind(kind: Kind, value: &Value) -> Option<Self> {
        let embed = Self {
            kind,
            url: web_address(value.get("url"))?,
            title: short(value.get("title"), 256),
            description: short(value.get("description"), 350),
            colour: value.get("color").and_then(whole).and_then(|colour| {
                u32::try_from(colour).ok().filter(|colour| *colour <= 0xff_ff_ff)
            }),
            site: value.get("provider").and_then(|site| short(site.get("name"), 256)),
            image: Media::checked(value.get("image")),
            thumbnail: Media::checked(value.get("thumbnail")),
            video: Media::checked(value.get("video")),
        };
        let shows = embed.title.is_some()
            || embed.description.is_some()
            || embed.image.is_some()
            || embed.thumbnail.is_some()
            || embed.video.is_some();
        shows.then_some(embed)
    }

    pub(crate) fn json(&self) -> String {
        let kind =
            KINDS.iter().find(|(kind, _)| *kind == self.kind).map_or("link", |(_, name)| name);
        let text = |value: &Option<String>| value.as_deref().map(quoted);
        let media = |value: &Option<Media>| value.as_ref().map(Media::json);
        let fields = [
            ("title", text(&self.title)),
            ("description", text(&self.description)),
            ("color", self.colour.map(|colour| colour.to_string())),
            ("provider", text(&self.site).map(|name| format!(r#"{{"name":{name}}}"#))),
            ("image", media(&self.image)),
            ("thumbnail", media(&self.thumbnail)),
            ("video", media(&self.video)),
        ];
        let mut json = format!(r#"{{"type":"{kind}","url":{}"#, quoted(&self.url));
        for (name, value) in fields {
            if let Some(value) = value {
                json.push_str(&format!(r#","{name}":{value}"#));
            }
        }
        json.push('}');
        json
    }
}
