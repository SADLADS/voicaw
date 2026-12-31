//! What's shown under a message for the links in it (`UrlPreviews.jsx`, `MessageEmbeds.jsx`, `linkPreviews.js`): its
//! sender's previews of pages, and what can be told from an address alone.

use std::sync::LazyLock;

use percent_encoding::percent_decode_str;
use regex::Regex;
use url::Url;

use super::{Forward, Message, Poll};
use crate::encryption::{Embed, Kind, Media, is_space, links_in};
use crate::server::Place;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    /// Words from a page, and a picture of it.
    Card(Embed),
    /// `link`: what's in the message.
    Picture {
        link: String,
        file: Media,
    },
    Video {
        link: String,
        file: Media,
    },
    /// A GIF site's page. `site`: what that's called.
    Gif {
        file: Media,
        site: Option<String>,
    },
    YouTube {
        id: String,
        link: String,
    },
    /// By its code.
    Invite(String),
    Event {
        guild: i64,
        event: i64,
        /// Which of a repeating one's: a date.
        on: Option<String>,
    },
}

impl Preview {
    /// Voicaw's own: another site hears nothing of it.
    pub fn is_ours(&self) -> bool {
        matches!(self, Self::Invite(_) | Self::Event { .. })
    }
}

impl Message {
    /// `place`: whose invites and events those in it are.
    pub fn previews(&self, place: &Place) -> Vec<Preview> {
        let Some(text) = self.body.text() else { return Vec::new() };
        match &self.plain {
            Some(plain) if plain.hides_previews => Vec::new(),
            // Where the server reads along, it's the one that looks at pages, and at files.
            Some(_) => previews(text, &self.embeds, place, false),
            None => previews(text, &self.embeds, place, true),
        }
    }

    /// There's something under it that can be taken away for everybody: a page's preview, one of our own, or a bot's panel.
    pub fn has_previews(&self, place: &Place) -> bool {
        let Some(plain) = self.plain.as_ref().filter(|plain| !plain.hides_previews) else {
            return false;
        };
        !plain.panels.is_empty() || !self.embeds.is_empty() || !self.previews(place).is_empty()
    }

    /// It's only the address of a GIF site's page, whose GIF is there: that's shown without it.
    pub fn is_only_gif(&self) -> bool {
        let is_shown = self.plain.as_ref().is_some_and(|plain| !plain.hides_previews);
        let Some(text) = self.body.text().filter(|_| is_shown) else { return false };
        let text = text.trim_matches(is_space);
        if text.contains(is_space) {
            return false;
        }
        let Ok(link) = Url::parse(text) else { return false };
        matches!(link.scheme(), "http" | "https")
            && self.embeds.iter().any(|embed| {
                embed.kind == Kind::Gif && embed.thumbnail.is_some() && embed.url == link.as_str()
            })
    }
}

/// `has_files`: links to what's a picture or a video by its name are shown as that.
fn previews(text: &str, embeds: &[Embed], place: &Place, has_files: bool) -> Vec<Preview> {
    if !text.contains("://") || Poll::read(text).is_some() {
        return Vec::new();
    }
    let links = links_in(Forward::read(text).map_or(text, |forward| forward.text));
    let (mut invites, mut events) = (Vec::new(), Vec::new());
    let (mut videos, mut files) = (Vec::new(), Vec::new());
    let add = |to: &mut Vec<Preview>, one| {
        if !to.contains(&one) {
            to.push(one);
        }
    };
    for link in &links {
        if let Some(event) = event(link, place) {
            add(&mut events, event);
        }
        if let Some(code) = invite(link, place) {
            add(&mut invites, Preview::Invite(code));
        } else if let Some(id) = youtube_video(link) {
            let is_it =
                |one: &Preview| matches!(one, Preview::YouTube { id: other, .. } if *other == id);
            if !videos.iter().any(is_it) {
                videos.push(Preview::YouTube { id, link: link.clone() });
            }
        } else if let Some(kind) = file(link).filter(|_| has_files) {
            let (link, file) =
                (link.clone(), Media { url: link.clone(), width: None, height: None });
            files.push(match kind {
                File::Picture => Preview::Picture { link, file },
                File::Video => Preview::Video { link, file },
            });
        }
    }
    let ours = |url: &str| {
        youtube_video(url).is_some() || invite(url, place).is_some() || event(url, place).is_some()
    };
    let cards = embeds.iter().filter(|embed| !ours(&embed.url)).cloned().map(from_sender);
    [cards.collect(), invites, events, videos, files].concat()
}

/// Those of its links that a preview is made for: the others are shown as they are.
pub(super) fn to_preview(text: &str, place: &Place) -> Vec<String> {
    // Nothing's shown under one.
    if Poll::read(text).is_some() {
        return Vec::new();
    }
    let is_shown = |link: &String| {
        youtube_video(link).is_some()
            || invite(link, place).is_some()
            || event(link, place).is_some()
            || file(link).is_some()
    };
    links_in(text).into_iter().filter(|link| !is_shown(link)).collect()
}

fn from_sender(embed: Embed) -> Preview {
    let link = embed.url.clone();
    match embed {
        Embed { kind: Kind::Gif, thumbnail: Some(file), site, .. } => Preview::Gif { file, site },
        Embed { kind: Kind::Image, thumbnail: Some(file), .. } => Preview::Picture { link, file },
        Embed { kind: Kind::Video, video: Some(file), title: None, description: None, .. } => {
            Preview::Video { link, file }
        }
        embed => Preview::Card(embed),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum File {
    Picture,
    Video,
}

fn file(link: &str) -> Option<File> {
    let url = Url::parse(link).ok()?;
    let ending = url.path().rsplit_once('.')?.1.to_ascii_lowercase();
    match &*ending {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" => Some(File::Picture),
        "mp4" | "webm" | "mov" | "m4v" => Some(File::Video),
        _ => None,
    }
}

/// Which video of YouTube's it leads to.
pub fn youtube_video(link: &str) -> Option<String> {
    static ID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[0-9A-Za-z_-]{6,20}$").expect("a pattern"));
    let url = Url::parse(link).ok()?;
    let host = url.host_str()?;
    let host = ["www.", "m.", "music."].iter().find_map(|it| host.strip_prefix(it)).unwrap_or(host);
    let mut parts = url.path().split('/').skip(1);
    let (first, second) = (parts.next().unwrap_or_default(), parts.next());
    let id = match host {
        "youtu.be" => first.to_owned(),
        "youtube.com" if url.path() == "/watch" => {
            url.query_pairs().find(|(name, _)| name == "v")?.1.into_owned()
        }
        "youtube.com" | "youtube-nocookie.com" if matches!(first, "shorts" | "live" | "embed") => {
            second?.to_owned()
        }
        _ => return None,
    };
    ID.is_match(&id).then_some(id)
}

/// Voicaw's own two addresses have the same invites, but not another server's.
fn is_ours(url: &Url, place: &Place) -> bool {
    let own = place.api();
    let is_it = |url: &Url| (url.host_str().map(str::to_owned), url.port());
    let host = url.host_str().unwrap_or_default();
    is_it(url) == is_it(own)
        || *place == Place::ours()
            && url.port().is_none()
            && (host == "voicaw.com" || host.ends_with(".voicaw.com"))
}

fn invite(link: &str, place: &Place) -> Option<String> {
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^/invite/([A-Za-z0-9-]{1,32})/?$").expect("a pattern"));
    let url = Url::parse(link).ok().filter(|url| is_ours(url, place))?;
    Some(PATH.captures(url.path())?[1].to_owned())
}

/// The guild and the channel that a link's to, if it's to one.
pub fn channel_link(link: &str, place: &Place) -> Option<(i64, i64)> {
    static PATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("^https?://[^/]+/guild/([0-9]+)/([0-9]+)/?$").expect("a pattern")
    });
    let found = PATH.captures(link)?;
    Url::parse(link).ok().filter(|url| is_ours(url, place))?;
    Some((found[1].parse().ok()?, found[2].parse().ok()?))
}

fn event(link: &str, place: &Place) -> Option<Preview> {
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^/guild/([0-9]+)(?:/[0-9]+)?/?$").expect("a pattern"));
    static DATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[0-9]{4}-[0-9]{2}-[0-9]{2}$").expect("a pattern"));
    let url = Url::parse(link).ok().filter(|url| is_ours(url, place))?;
    let guild = PATH.captures(url.path())?[1].parse().ok()?;
    let asked = |name: &str| {
        url.query_pairs().find(|(it, _)| it == name).map(|(_, value)| value.into_owned())
    };
    let event = asked("event").filter(|it| it.bytes().all(|byte| byte.is_ascii_digit()))?;
    let on = asked("on").filter(|on| DATE.is_match(on));
    Some(Preview::Event { guild, event: event.parse().ok()?, on })
}

/// What a file's called: the last part of its address, or where it is.
pub fn file_name(link: &str) -> String {
    let name = || {
        let url = Url::parse(link).ok()?;
        let last = url.path().split('/').rfind(|part| !part.is_empty()).unwrap_or_default();
        // A sign that's no code: today's app gives up on all of it.
        let is_whole = last.split('%').skip(1).all(|code| {
            code.len() >= 2 && code.bytes().take(2).all(|byte| byte.is_ascii_hexdigit())
        });
        let name = percent_decode_str(is_whole.then_some(last)?).decode_utf8().ok()?;
        Some(if name.is_empty() { url.host_str()?.to_owned() } else { name.into_owned() })
    };
    name().unwrap_or_else(|| link.to_owned())
}

/// Whose it is, for somebody to decide whether they want it.
pub fn site(link: &str) -> String {
    let url = Url::parse(link).ok();
    let host = url.as_ref().and_then(Url::host_str).unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn links_are_told_apart_as_in_todays_app() {
        let recorded: Value =
            serde_json::from_str(include_str!("../../../vectors/data/links.json")).unwrap();
        let ours = Place::ours();
        for case in recorded["links"].as_array().unwrap() {
            let link = case["link"].as_str().unwrap();
            let event = event(link, &ours).map(|event| match event {
                Preview::Event { guild, event, on } => json!([guild, event, on]),
                _ => Value::Null,
            });
            let kind = file(link).map(|kind| match kind {
                File::Picture => "image",
                File::Video => "video",
            });
            let found = json!({
                "link": link, "youtube": youtube_video(link), "kind": kind, "name": file_name(link), "site": site(link),
                "invite": invite(link, &ours), "event": event,
            });
            assert_eq!(&found, case);
        }
    }

    fn page(kind: Kind, url: &str) -> Embed {
        let file = Media { url: format!("{url}.jpg"), width: Some(4), height: Some(3) };
        let title = matches!(kind, Kind::Link | Kind::Article).then(|| "A page".to_owned());
        Embed {
            kind,
            url: url.into(),
            title,
            description: None,
            colour: None,
            site: None,
            image: None,
            thumbnail: Some(file.clone()),
            video: Some(file),
        }
    }

    #[test]
    fn a_message_has_its_senders_previews_first() {
        let text = "https://a.test/x https://a.test/cat.png https://youtu.be/dQw4w9WgXcQ \
            https://www.youtube.com/watch?v=dQw4w9WgXcQ https://voicaw.com/invite/cool";
        let ours = Place::ours();
        let embeds = [
            page(Kind::Link, "https://a.test/x"),
            page(Kind::Link, "https://youtu.be/dQw4w9WgXcQ"),
        ];
        let shown = previews(text, &embeds, &ours, true);
        assert!(matches!(
            &shown[..],
            [Preview::Card(_), Preview::Invite(code), Preview::YouTube { .. }, Preview::Picture { .. }]
                if code == "cool"
        ));
        // Without other sites, only what's Voicaw's own.
        assert_eq!(shown.iter().position(Preview::is_ours), Some(1));
        assert_eq!(shown.iter().filter(|one| one.is_ours()).count(), 1);
        let forward = format!("fwd:v1:{{}}\n{text}");
        assert_eq!(previews(&forward, &embeds, &ours, true), shown);
        let poll = r#"poll:v1:{"q":"https://a.test/cat.png","o":[{"id":"aaaaaaaa","t":"a"}]}"#;
        assert_eq!(previews(poll, &[], &ours, true), []);
        // Another server's own.
        let other = Place::new("https://chat.test/api/", "wss://chat.test/api/socket").unwrap();
        assert_eq!(previews("https://voicaw.com/invite/cool", &[], &other, true), []);
        assert_eq!(
            previews("https://chat.test/invite/cool", &[], &other, true),
            [Preview::Invite("cool".into())]
        );
    }

    #[test]
    fn a_link_to_a_channel() {
        let of = |link: &str| channel_link(link, &Place::ours());
        assert_eq!(of("https://app.voicaw.com/guild/5/61"), Some((5, 61)));
        assert_eq!(of("https://app.voicaw.com/guild/5/61/"), Some((5, 61)));
        for other in ["guild/5", "guild/5/61?in=2", "guild/5/61/7", "guild/a/61"] {
            assert_eq!(of(&format!("https://app.voicaw.com/{other}")), None, "{other}");
        }
        assert_eq!(of("https://a.test/guild/5/61"), None);
    }

    #[test]
    fn what_is_only_a_file_is_shown_as_one() {
        let shown = |kind| {
            let embed = page(kind, "https://a.test/x");
            previews("https://a.test/x", &[embed], &Place::ours(), true).remove(0)
        };
        assert!(matches!(shown(Kind::Image), Preview::Picture { link, file }
            if link == "https://a.test/x" && file.url == "https://a.test/x.jpg"));
        assert!(matches!(shown(Kind::Video), Preview::Video { .. }));
        assert!(matches!(shown(Kind::Article), Preview::Card(_)));
    }
}
