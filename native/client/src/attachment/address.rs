//! A file's address: where it is, and after `#`, which the server never sees, what opens it and what it is
//! (`client/src/services/attachmentCrypto.js`).

use std::sync::{Arc, LazyLock};

use data_encoding::BASE64URL_NOPAD;
use regex::Regex;
use url::form_urlencoded;

use super::Source;

const MOST_PAGES: u32 = 10_000;
/// What it is when it could be something else than it says.
const FILE: &str = "application/octet-stream";

#[derive(Clone, PartialEq)]
pub struct Address {
    /// Where the encrypted file is.
    pub url: String,
    pub key: String,
    /// It isn't encrypted, and has no key: a bot sent it. No address that's in a message says so.
    pub is_plain: bool,
    /// None for the older kind, encrypted in one piece.
    pub nonce: Option<String>,
    /// Only a type that can't hold a program.
    pub kind: String,
    /// Before it was encrypted. The newer kind always says.
    pub size: Option<u64>,
    /// Width and height of a picture or video.
    pub shape: Option<(u32, u32)>,
    pub is_spoiler: bool,
    /// Where its smaller picture is, encrypted with the same key.
    pub poster: Option<String>,
    /// Of a PDF.
    pub pages: Option<u32>,
    /// Of a video or sound, in seconds.
    pub length: Option<f64>,
    /// It's a voice message: how loud each part of it is, if it says.
    pub voice: Option<Option<Vec<u8>>>,
    /// It isn't sent yet: then it's only here, and what's above of where it is and what opens it means nothing.
    pub here: Option<Here>,
}

/// A file on this device.
#[derive(Clone, PartialEq)]
pub struct Here {
    pub file: Source,
    /// Its smaller picture.
    pub small: Option<Arc<[u8]>>,
}

impl std::fmt::Debug for Address {
    /// Without its key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Address({}, {})", self.url, self.kind)
    }
}

/// The type a file may be opened as. Whoever sent it wrote it, so only those that can't hold a program.
pub(crate) fn safe(kind: &str) -> String {
    static SAFE: LazyLock<Regex> = LazyLock::new(|| {
        let archives = "zip|gzip|x-7z-compressed|x-tar|x-rar-compressed";
        let kinds = format!(
            r"^(image/(png|jpeg|gif|webp|avif|bmp)|(video|audio)/[a-z0-9.+-]+|application/(pdf|epub\+zip|{archives})|text/plain)$"
        );
        Regex::new(&kinds).expect("it's a pattern")
    });
    let kind = kind.split(';').next().unwrap_or_default().trim().to_lowercase();
    if SAFE.is_match(&kind) && !kind.contains("xml") { kind } else { FILE.into() }
}

/// Written in digits alone, and not 0.
fn number(text: &str) -> Option<u32> {
    let is_plain = text.bytes().all(|byte| byte.is_ascii_digit()) && !text.starts_with('0');
    text.parse().ok().filter(|_| is_plain)
}

impl Address {
    /// None for any other link.
    pub fn read(address: &str) -> Option<Self> {
        let (url, about) = address.split_once('#')?;
        let about: Vec<_> = form_urlencoded::parse(about.as_bytes()).collect();
        let get = |name: &str| about.iter().find(|(key, _)| key == name).map(|(_, value)| &**value);
        let is_letter = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        let is_plain = |text: &&str| !text.is_empty() && text.bytes().all(is_letter);

        let key = get("k").filter(|key| !key.is_empty())?;
        let digits = |size: &&str| size.bytes().all(|byte| byte.is_ascii_digit());
        let size = get("s").filter(digits).and_then(|size| size.parse().ok());
        let nonce = match get("v")? {
            "1" => None,
            "2" => {
                let nonce = get("n").filter(is_plain).filter(|nonce| nonce.len() == 16)?;
                size?;
                Some(nonce.to_owned())
            }
            _ => return None,
        };
        let is_new = nonce.is_some();
        let seconds = |length: &str| length.trim().parse().ok().filter(|it: &f64| it.is_finite());
        let loudness = |text: &str| {
            let is_right = is_plain(&text) && (2..=342).contains(&text.len());
            let bytes = BASE64URL_NOPAD.decode(text.as_bytes()).ok();
            bytes.filter(|bytes| is_right && !bytes.is_empty())
        };
        // Only a file in the same folder, so it can't send anybody anywhere else.
        let poster =
            get("p").filter(|name| name.strip_suffix(".bin").is_some_and(|name| is_plain(&name)));
        let folder = url.rfind('/').map_or("", |end| &url[..=end]);
        Some(Self {
            url: url.to_owned(),
            key: key.to_owned(),
            is_plain: false,
            kind: safe(get("t").unwrap_or_default()),
            size,
            shape: get("w").and_then(number).zip(get("h").and_then(number)),
            is_spoiler: get("sp") == Some("1"),
            poster: poster.map(|name| format!("{folder}{name}")),
            pages: get("pg").and_then(number).filter(|pages| *pages <= MOST_PAGES),
            length: get("d").filter(|_| is_new).and_then(seconds).filter(|length| *length > 0.),
            voice: (is_new && get("vm") == Some("1")).then(|| get("wf").and_then(loudness)),
            nonce,
            here: None,
        })
    }

    /// As it goes in a message.
    pub fn written(&self) -> String {
        let start = format!("{}#", self.url);
        let length = start.len();
        let mut about = form_urlencoded::Serializer::for_suffix(start, length);
        about.extend_pairs([
            ("v", if self.nonce.is_some() { "2" } else { "1" }),
            ("k", &self.key),
            ("t", &self.kind),
        ]);
        let mut add = |name: &str, value: Option<String>| {
            if let Some(value) = value {
                about.append_pair(name, &value);
            }
        };
        add("s", self.size.map(|size| size.to_string()));
        add("n", self.nonce.clone());
        add("w", self.shape.map(|(width, _)| width.to_string()));
        add("h", self.shape.map(|(_, height)| height.to_string()));
        // To a tenth of a second.
        add("d", self.length.map(|length| ((length * 10.).round() / 10.).to_string()));
        let name = |poster: &String| poster.rsplit('/').next().unwrap_or_default().to_owned();
        add("p", self.poster.as_ref().map(name));
        add("sp", self.is_spoiler.then(|| "1".into()));
        add("pg", self.pages.map(|pages| pages.to_string()));
        add("vm", self.voice.as_ref().map(|_| "1".into()));
        add("wf", self.voice.iter().flatten().next().map(|bytes| BASE64URL_NOPAD.encode(bytes)));
        about.finish()
    }
}
