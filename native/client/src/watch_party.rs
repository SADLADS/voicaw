//! Watch Together (`voice/watchParty.js`, `hooks/useWatchPartySync.js`): everybody in a voice channel sees the same video at
//! the same point. The server keeps what's on and where it was when; each app works out where it is now, and has its own
//! player follow. The server can read all of it.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;
use url::form_urlencoded::{byte_serialize, parse};

use crate::chat::youtube_video;
use crate::i18n::Language;
use crate::server::{Failure, Server};

/// How often a player is looked at.
pub const EVERY: Duration = Duration::from_millis(500);

/// A video.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Item {
    pub id: i64,
    /// `youtube`, or `media`: the guild's own server.
    pub source: String,
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    /// In seconds. None until a player has said, and of what's live.
    #[serde(default)]
    pub duration: Option<f64>,
    /// About one of the guild's own server.
    #[serde(default)]
    pub media: Option<Media>,
    pub added_by: Option<i64>,
}

impl Item {
    /// It's of the guild's own server.
    pub fn is_media(&self) -> bool {
        self.source == "media"
    }

    /// Who made it, or what it's an episode of.
    pub fn about(&self, language: Language) -> Option<String> {
        match &self.media {
            Some(media) => media.about(language),
            None => self.author.clone(),
        }
    }
}

/// The guild's own server for films and shows (Jellyfin or Emby).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct MediaServer {
    pub name: String,
    pub url: String,
}

impl MediaServer {
    /// The item that a link to its own web page is for.
    fn item(&self, link: &str) -> Option<String> {
        static ID: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[\w-]{1,64}$").expect("a pattern"));
        let (link, server) = (Url::parse(link).ok()?, Url::parse(&self.url).ok()?);
        let under = server.path().strip_suffix('/').unwrap_or(server.path());
        if link.origin() != server.origin() || !link.path().starts_with(under) {
            return None;
        }
        // Its pages are told apart after the #.
        let after = link.fragment().and_then(|it| it.split_once('?')).map(|(_, after)| after);
        let asked = after.or(link.query())?;
        let (_, id) = parse(asked.as_bytes()).find(|(key, _)| key == "id")?;
        ID.is_match(&id).then(|| id.into_owned())
    }
}

/// What the guild's server says of a video or a show.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Media {
    #[serde(rename = "type")]
    kind: String,
    series: Option<String>,
    season: Option<i64>,
    episode: Option<i64>,
    year: Option<i64>,
    pub image_url: Option<String>,
}

impl Media {
    /// It has episodes, and can't be watched itself.
    pub fn is_show(&self) -> bool {
        self.kind == "Series"
    }

    /// Its picture is as wide as a video, not a poster.
    pub fn is_wide(&self) -> bool {
        matches!(&*self.kind, "Episode" | "Video")
    }

    fn number(&self, language: Language) -> Option<String> {
        let (season, episode) = (self.season?, self.episode?);
        let key = "voice.watchParty.media.episodeNumber";
        Some(language.text(key, &[("season", &season), ("episode", &episode)]))
    }

    /// The show it's of and which episode, or when it's from.
    pub fn about(&self, language: Language) -> Option<String> {
        if self.is_show() {
            return Some(language.text("voice.watchParty.media.show", &[]));
        }
        match &self.series {
            Some(series) => {
                let parts: Vec<_> =
                    [Some(series.clone()), self.number(language)].into_iter().flatten().collect();
                Some(parts.join(" · "))
            }
            None => self.year.map(|year| year.to_string()),
        }
    }

    /// Among a show's episodes, whose name goes without saying.
    pub fn about_in_show(&self, language: Language) -> Option<String> {
        self.number(language).or_else(|| self.about(language))
    }
}

/// Which video.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Hash)]
pub enum Video {
    #[serde(rename = "video_id")]
    Youtube(String),
    /// Of the guild's own server.
    #[serde(rename = "media_id")]
    Media(String),
}

impl Video {
    pub fn id(&self) -> &str {
        match self {
            Self::Youtube(id) | Self::Media(id) => id,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Party {
    pub current: Item,
    #[serde(default)]
    pub queue: Vec<Item>,
    pub playing: bool,
    /// Where `current` was, in seconds, when the server's clock said `updated_at`, in ms.
    position: f64,
    updated_at: f64,
}

impl Party {
    /// None: there isn't any.
    pub fn read(said: &Value) -> Option<Self> {
        Self::deserialize(said).ok()
    }

    /// Where it is, in seconds, when the server's clock says `now`.
    pub fn position(&self, now: f64) -> f64 {
        let since = if self.playing { (now - self.updated_at).max(0.) / 1000. } else { 0. };
        let position = self.position + since;
        self.current.duration.map_or(position, |end| position.min(end))
    }
}

/// What somebody did, or that a video was over.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Entry {
    pub id: i64,
    /// In ms since 1970.
    pub at: i64,
    /// None: the server went on by itself.
    #[serde(default)]
    pub user_id: Option<i64>,
    #[serde(flatten)]
    pub did: Did,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Did {
    Add,
    Remove,
    /// To that number in the queue.
    Move {
        to: u32,
    },
    Play,
    Pause,
    /// In seconds.
    Seek {
        from: f64,
        to: f64,
    },
    Skip,
    Ended,
}

impl Did {
    /// The words for it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Add => "voice.watchParty.activity.add",
            Self::Remove => "voice.watchParty.activity.remove",
            Self::Move { .. } => "voice.watchParty.activity.move",
            Self::Play => "voice.watchParty.activity.play",
            Self::Pause => "voice.watchParty.activity.pause",
            Self::Seek { .. } => "voice.watchParty.activity.seek",
            Self::Skip => "voice.watchParty.activity.skip",
            Self::Ended => "voice.watchParty.activity.ended",
        }
    }
}

/// What was done in a channel, the oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Log(Vec<Entry>);

impl Log {
    /// As many as the server keeps.
    const MOST: usize = 100;

    /// All of it. What a later server has that we don't know is left out.
    pub fn read(said: &Value) -> Self {
        let all = said.as_array().into_iter().flatten();
        Self(all.filter_map(|one| Entry::deserialize(one).ok()).collect())
    }

    /// Something else was done.
    pub fn add(&mut self, said: &Value) {
        let Ok(entry) = Entry::deserialize(said) else { return };
        if self.0.iter().all(|one| one.id != entry.id) {
            self.0.push(entry);
            let over = self.0.len().saturating_sub(Self::MOST);
            self.0.drain(..over);
        }
    }

    pub fn newest_first(&self) -> impl ExactSizeIterator<Item = &Entry> {
        self.0.iter().rev()
    }
}

/// What a search found.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Found {
    #[serde(flatten)]
    pub video: Video,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub live: bool,
    /// Empty for YouTube's.
    #[serde(flatten)]
    pub media: Media,
}

/// What's in the box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    Nothing,
    /// A link to this video.
    Video(Video),
    /// Another link.
    Link,
    /// To be searched for.
    Words,
}

impl Typed {
    /// `server`: the guild's own.
    pub fn read(text: &str, server: Option<&MediaServer>) -> Self {
        static LINK: LazyLock<Regex> = LazyLock::new(|| {
            let link = r"(?i)^(https?://|www\.)\S+$|^((m|music)\.)?youtu(\.be|be\.com)/\S*$";
            Regex::new(link).expect("a pattern")
        });
        let text = text.trim();
        if text.is_empty() {
            return Self::Nothing;
        }
        if !text.contains(char::is_whitespace) {
            let start = text.get(..8).unwrap_or(text).to_ascii_lowercase();
            let has_scheme = start.starts_with("http://") || start.starts_with("https://");
            let link = if has_scheme { text.to_owned() } else { format!("https://{text}") };
            if let Some(video) = youtube_video(&link) {
                return Self::Video(Video::Youtube(video));
            }
            if let Some(item) = server.and_then(|server| server.item(text)) {
                return Self::Video(Video::Media(item));
            }
        }
        if LINK.is_match(text) { Self::Link } else { Self::Words }
    }
}

/// The server's, as far as we know. All in ms since 1970.
#[derive(Debug, Default)]
pub struct Clock {
    /// How far it's ahead of ours.
    ahead: f64,
    /// How long the quickest answer took: it's known to within half of that.
    quickest: Option<f64>,
}

impl Clock {
    pub fn at(&self, ours: f64) -> f64 {
        ours + self.ahead
    }

    /// Some news said what it was. That took a while to come, so it's at least as far ahead.
    pub fn hear(&mut self, said: &Value, ours: f64) {
        if let Some(theirs) = said.as_f64() {
            self.ahead = self.ahead.max(theirs - ours);
        }
    }

    /// An answer said it, to what was asked at `sent`.
    pub fn hear_answer(&mut self, said: &Value, sent: f64, ours: f64) {
        let took = ours - sent;
        if let Some(theirs) = said.as_f64()
            && self.quickest.is_none_or(|quickest| took <= quickest)
        {
            self.quickest = Some(took);
            self.ahead = theirs + took / 2. - ours;
        }
    }
}

/// Of a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Playing,
    Loading,
    Paused,
    /// It shows its first picture, or nothing yet. Going to a point in it would start it.
    Waiting,
    Ended,
}

/// What a player says of itself, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub state: State,
    pub at: f64,
    /// 0: not known.
    pub duration: f64,
}

/// What a player has to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    /// The party's video, from there.
    Load {
        from: f64,
        plays: bool,
    },
    Play,
    Pause,
    Seek(f64),
}

/// Keeps one player with the party.
#[derive(Debug, Default)]
pub struct Follower {
    /// Which video it was given.
    item: Option<i64>,
    played: Option<Instant>,
    sought: Option<Instant>,
    tries: u32,
}

impl Follower {
    /// Off by more than this, in seconds, it's put right.
    const PLAYING: f64 = 2.;
    const PAUSED: f64 = 0.75;
    /// It wouldn't start this many times.
    const REFUSED: u32 = 3;

    /// `item`: the one that the player opens with by itself.
    pub fn of(item: i64) -> Self {
        Self { item: Some(item), ..Self::default() }
    }

    /// It was given this one.
    pub fn has_loaded(&self, item: i64) -> bool {
        self.item == Some(item)
    }

    /// It has to be pressed to start.
    pub fn is_blocked(&self) -> bool {
        self.tries >= Self::REFUSED
    }

    /// The party changed: what's to be done isn't put off.
    pub fn hurry(&mut self) {
        (self.played, self.sought) = (None, None);
    }

    pub fn follow(&mut self, party: &Party, expected: f64, seen: Seen, now: Instant) -> Vec<Do> {
        let is_past = |last: Option<Instant>, wait: u64| {
            last.is_none_or(|last| now.duration_since(last) > Duration::from_millis(wait))
        };
        if self.item != Some(party.current.id) {
            *self = Self {
                item: Some(party.current.id),
                played: Some(now),
                sought: Some(now),
                tries: 0,
            };
            return vec![Do::Load { from: expected, plays: party.playing }];
        }
        let off = (seen.at - expected).abs();
        let mut todo = Vec::new();
        if !party.playing {
            self.tries = 0;
            if matches!(seen.state, State::Playing | State::Loading) {
                todo.push(Do::Pause);
            }
            if off > Self::PAUSED && is_past(self.sought, 1000) {
                self.sought = Some(now);
                todo.push(match seen.state {
                    State::Waiting => Do::Load { from: expected, plays: false },
                    _ => Do::Seek(expected),
                });
            }
            return todo;
        }
        let is_at_end = party.current.duration.is_some_and(|end| expected >= end - 0.5);
        match seen.state {
            State::Playing => {
                self.tries = 0;
                if off > Self::PLAYING && is_past(self.sought, 3000) {
                    self.sought = Some(now);
                    todo.push(Do::Seek(expected));
                }
            }
            State::Loading => {}
            _ if !is_at_end && is_past(self.played, 1500) => {
                self.played = Some(now);
                self.tries += 1;
                if off > Self::PAUSED {
                    todo.push(Do::Seek(expected));
                }
                todo.push(Do::Play);
            }
            _ => {}
        }
        todo
    }

    /// It was pressed.
    pub fn retry(&mut self, expected: f64) -> [Do; 2] {
        self.tries = 0;
        [Do::Seek(expected), Do::Play]
    }
}

/// YouTube's own player, told what to do in its page.
pub mod youtube {
    use super::{Do, Seen, State, Value, json};

    /// What it opens with.
    pub fn address(site: &str, video: &str, from: f64, plays: bool) -> String {
        let (from, plays) = (from.max(0.) as u64, u8::from(plays));
        format!(
            "{site}/embed/{video}?controls=0&disablekb=1&fs=0&playsinline=1&rel=0&iv_load_policy=3&start={from}&autoplay={plays}"
        )
    }

    /// Answered with what [`seen`] reads.
    pub const LOOK: &str = "(() => { const player = document.getElementById('movie_player'); \
        return player?.getPlayerState && [player.getPlayerState(), player.getCurrentTime(), player.getDuration()]; })()";

    /// None: it isn't there yet.
    pub fn seen(answer: &str) -> Option<Seen> {
        let answer: Value = serde_json::from_str(answer).ok()?;
        let state = match answer[0].as_i64()? {
            0 => State::Ended,
            1 => State::Playing,
            2 => State::Paused,
            3 => State::Loading,
            _ => State::Waiting,
        };
        let seconds = |at: usize| answer[at].as_f64().unwrap_or(0.);
        Some(Seen { state, at: seconds(1), duration: seconds(2) })
    }

    fn call(function: &str, given: &[Value]) -> String {
        let given: Vec<_> = given.iter().map(Value::to_string).collect();
        format!("document.getElementById('movie_player')?.{function}?.({})", given.join(", "))
    }

    /// `video`: the party's.
    pub fn told(what: Do, video: &str) -> String {
        match what {
            Do::Load { from, plays } => {
                let function = if plays { "loadVideoById" } else { "cueVideoById" };
                call(function, &[json!({ "videoId": video, "startSeconds": from })])
            }
            Do::Play => call("playVideo", &[]),
            Do::Pause => call("pauseVideo", &[]),
            Do::Seek(to) => call("seekTo", &[json!(to), json!(true)]),
        }
    }

    /// 0 to 100.
    pub fn loud(volume: u8) -> String {
        if volume == 0 {
            return call("mute", &[]);
        }
        format!("{}; {}", call("unMute", &[]), call("setVolume", &[json!(volume)]))
    }
}

/// 0:07, 3:25, 1:02:09.
pub fn clock(seconds: f64) -> String {
    let all = seconds.max(0.) as u64;
    let (hours, minutes, seconds) = (all / 3600, all % 3600 / 60, all % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A guild, and a voice channel of it.
pub type Place = (i64, i64);

fn path((guild, channel): Place, what: &str) -> String {
    format!("guilds/{guild}/channels/{channel}/watch-party{what}")
}

/// What's on there. Changing it answers the same: `party`, and the server's clock as `server_time`.
pub async fn ask(server: &Server, place: Place) -> Result<Value, Failure> {
    server.get(path(place, "")).send().await
}

/// Goes on or stops, or to another point, for everybody. `item`: the video that's meant, as another may be on by then.
pub async fn play(
    server: &Server,
    place: Place,
    item: i64,
    playing: Option<bool>,
    position: Option<f64>,
) -> Result<Value, Failure> {
    let mut body = json!({ "itemId": item });
    if let Some(playing) = playing {
        body["playing"] = playing.into();
    }
    if let Some(position) = position {
        body["position"] = position.into();
    }
    server.ask(Method::PUT, path(place, "/playback")).with(&body).send().await
}

pub async fn skip(server: &Server, place: Place, item: i64) -> Result<Value, Failure> {
    let body = json!({ "itemId": item });
    server.ask(Method::POST, path(place, "/skip")).with(&body).send().await
}

/// Answers what's on, too.
pub async fn add(server: &Server, place: Place, video: &Video) -> Result<Value, Failure> {
    let body = match video {
        Video::Youtube(id) => json!({ "videoId": id }),
        Video::Media(id) => json!({ "mediaId": id }),
    };
    server.ask(Method::POST, path(place, "/queue")).with(&body).send().await
}

pub async fn remove(server: &Server, place: Place, item: i64) -> Result<Value, Failure> {
    server.ask(Method::DELETE, path(place, &format!("/queue/{item}"))).send().await
}

/// `before`: None is the end.
pub async fn move_before(
    server: &Server,
    place: Place,
    item: i64,
    before: Option<i64>,
) -> Result<Value, Failure> {
    let body = json!({ "beforeId": before });
    server.ask(Method::PUT, path(place, &format!("/queue/{item}/move"))).with(&body).send().await
}

/// Where to look for videos. The server does it: neither sees us.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    Youtube(String),
    Media(String),
    /// The episodes of this show on the guild's server.
    Episodes(String),
}

pub async fn search(server: &Server, place: Place, what: &Search) -> Result<Vec<Found>, Failure> {
    let encoded = |text: &str| byte_serialize(text.as_bytes()).collect::<String>();
    let path = path(
        place,
        &match what {
            Search::Youtube(words) => format!("/search?q={}", encoded(words)),
            Search::Media(words) => format!("/media-search?q={}", encoded(words)),
            Search::Episodes(show) => format!("/media-episodes/{}", encoded(show)),
        },
    );
    let said: Value = server.get(path).send().await?;
    let all = said["results"].as_array().into_iter().flatten();
    Ok(all.filter_map(|one| Found::deserialize(one).ok()).collect())
}

/// The first player to know how long a video is says so, and the server goes on to the next by itself.
pub async fn tell_duration(
    server: &Server,
    place: Place,
    item: i64,
    seconds: f64,
) -> Result<(), Failure> {
    let body = json!({ "itemId": item, "duration": seconds });
    server.ask(Method::PUT, path(place, "/duration")).with(&body).done().await
}

/// Where one of the guild's own server plays from: straight from there. The addresses have its token in them, so they're never
/// written down.
#[derive(Clone, Deserialize)]
#[serde(tag = "type", content = "url", rename_all = "lowercase")]
pub enum Source {
    File(String),
    /// As a list of files, converted while it's watched.
    Hls(String),
}

/// It's made ready there, at what `item` is.
pub async fn source(server: &Server, place: Place, item: i64) -> Result<Source, Failure> {
    server.get(path(place, &format!("/stream/{item}"))).send().await
}

/// How often it's asked for, and how long after the last time.
pub const SOURCE_TRIES: u32 = 4;
pub const SOURCE_AGAIN: Duration = Duration::from_millis(1500);

/// Who has only just joined may not be known to be there yet, and a media server may take long.
pub fn may_source_come(failure: &Failure) -> bool {
    matches!(failure.status, None | Some(403 | 502))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn party(changes: Value) -> Party {
        let mut party = json!({
            "current": { "id": 1, "source": "youtube", "video_id": "aaa", "title": "A", "author": null, "duration": 100, "added_by": 7 },
            "queue": [], "playing": true, "position": 10, "updated_at": 1_000_000,
        });
        for (key, value) in changes.as_object().unwrap() {
            party[key] = value.clone();
        }
        Party::read(&party).unwrap()
    }

    #[test]
    fn a_video_moves_on_by_the_servers_clock() {
        assert_eq!(party(json!({})).position(1_005_000.), 15.);
        assert_eq!(party(json!({})).position(2_000_000.), 100.);
        // Not before where it was said to be.
        assert_eq!(party(json!({})).position(999_000.), 10.);
        assert_eq!(party(json!({ "playing": false })).position(1_005_000.), 10.);
        let live = json!({ "id": 1, "source": "youtube", "duration": null, "added_by": null });
        assert_eq!(party(json!({ "current": live })).position(2_000_000.), 1010.);
        assert_eq!(Party::read(&Value::Null), None);
    }

    #[test]
    fn a_link_is_added_and_words_are_searched_for() {
        let video = |text| {
            assert_eq!(Typed::read(text, None), Typed::Video(Video::Youtube("dQw4w9WgXcQ".into())))
        };
        video("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=4");
        video(" youtu.be/dQw4w9WgXcQ ");
        video("HTTPS://m.youtube.com/shorts/dQw4w9WgXcQ");
        video("music.youtube.com/watch?v=dQw4w9WgXcQ");
        for link in ["https://vimeo.com/1", "www.example.com", "youtube.com/feed", "youtu.be/"] {
            assert_eq!(Typed::read(link, None), Typed::Link, "{link}");
        }
        for words in ["me at the zoo", "dQw4w9WgXcQ", "zoo", "example.com", "see https://a.b"] {
            assert_eq!(Typed::read(words, None), Typed::Words, "{words}");
        }
        assert_eq!(Typed::read("  ", None), Typed::Nothing);
    }

    #[test]
    fn links_to_the_guilds_server_are_its_videos() {
        let typed = |text, url: &str| {
            let server = MediaServer { name: "Films".into(), url: url.into() };
            Typed::read(text, Some(&server))
        };
        let item = |id: &str| Typed::Video(Video::Media(id.into()));
        let server = "https://media.example.com";
        let link = "https://media.example.com/web/#/details?id=56c8ee1a5415471a&serverId=x";
        assert_eq!(typed(link, server), item("56c8ee1a5415471a"));
        assert_eq!(Typed::read(link, None), Typed::Link);
        let link = " https://media.example.com/web/index.html#!/item?id=6&serverId=x ";
        assert_eq!(typed(link, server), item("6"));
        let under = "https://example.com/jellyfin";
        let link = "https://example.com/jellyfin/web/#/details?id=abc";
        assert_eq!(typed(link, under), item("abc"));
        for (link, of) in [
            ("https://example.com/other/web/#/details?id=abc", under),
            ("https://elsewhere.example.com/web/#/details?id=abc", server),
            ("https://media.example.com/web/#/home", server),
            ("https://media.example.com/web/#/details?id=../x", server),
        ] {
            assert_eq!(typed(link, of), Typed::Link, "{link}");
        }
        assert_eq!(typed("a film", server), Typed::Words);
    }

    #[test]
    fn what_was_found_says_what_it_is() {
        let found = |said: Value| Found::deserialize(said).unwrap();
        let english = Language::default();
        let one = found(json!({ "video_id": "a", "title": "A", "duration": 19, "live": false }));
        assert_eq!((one.video, one.media), (Video::Youtube("a".into()), Media::default()));
        let one = found(json!({
            "media_id": "m", "type": "Episode", "title": "Pilot", "series": "Clouds", "season": 1,
            "episode": 2, "year": 1999, "duration": 60, "image_url": null,
        }));
        assert_eq!(one.video, Video::Media("m".into()));
        assert!(one.media.is_wide() && !one.media.is_show());
        assert_eq!(one.media.about(english).unwrap(), "Clouds · S1 E2");
        assert_eq!(one.media.about_in_show(english).unwrap(), "S1 E2");
        let show = found(json!({ "media_id": "s", "type": "Series", "year": 1999 }));
        assert!(show.media.is_show());
        assert_eq!(show.media.about(english).unwrap(), "Show");
        let film = found(json!({ "media_id": "f", "type": "Movie", "series": null, "year": 1999 }));
        assert_eq!(film.media.about(english).unwrap(), "1999");
        let on = json!({ "id": 1, "source": "media", "media_id": "f", "media": { "type": "Movie", "year": 1999 }, "added_by": 7 });
        assert_eq!(party(json!({ "current": on })).current.about(english).unwrap(), "1999");
    }

    #[test]
    fn what_was_done_is_kept_once_each() {
        let did = |id: i64, action: &str| json!({ "id": id, "at": 5, "user_id": 7, "action": action, "title": "A" });
        let mut log = Log::read(&json!([did(1, "add"), did(2, "dance")]));
        log.add(&did(1, "add"));
        let mut sought = did(3, "seek");
        (sought["from"], sought["to"]) = (json!(1.5), json!(60));
        log.add(&sought);
        log.add(&json!({ "id": 4, "at": 6, "user_id": null, "action": "ended", "title": null }));
        let all: Vec<_> = log.newest_first().map(|one| (one.id, one.did)).collect();
        assert_eq!(all, [(4, Did::Ended), (3, Did::Seek { from: 1.5, to: 60. }), (1, Did::Add)]);
        for id in 10..200 {
            log.add(&did(id, "play"));
        }
        assert_eq!(log.newest_first().len(), 100);
        assert_eq!(log.newest_first().next().unwrap().id, 199);
    }

    #[test]
    fn the_quickest_answer_sets_the_clock() {
        let mut clock = Clock::default();
        clock.hear_answer(&json!(5100), 1000., 1200.);
        assert_eq!(clock.at(1200.), 5200.);
        // A slower one knows less.
        clock.hear_answer(&json!(9000), 2000., 3000.);
        assert_eq!(clock.at(1200.), 5200.);
        // News can only say that it's further.
        clock.hear(&json!(5000), 1200.);
        assert_eq!(clock.at(1200.), 5200.);
        clock.hear(&json!(5300), 1200.);
        assert_eq!(clock.at(1200.), 5300.);
        clock.hear(&Value::Null, 1200.);
        assert_eq!(clock.at(1200.), 5300.);
    }

    #[test]
    fn a_player_is_kept_with_the_others() {
        let begin = Instant::now();
        let after = |ms: u64| begin + Duration::from_millis(ms);
        let seen = |state, at| Seen { state, at, duration: 100. };
        let (on, off) = (party(json!({})), party(json!({ "playing": false })));
        let mut it = Follower::of(1);
        // What it opened with isn't loaded again.
        assert_eq!(it.follow(&on, 10., seen(State::Loading, 0.), begin), []);
        assert_eq!(it.follow(&on, 11., seen(State::Playing, 9.5), after(500)), []);
        assert_eq!(it.follow(&on, 30., seen(State::Playing, 9.5), after(1000)), [Do::Seek(30.)]);
        // That takes a while.
        assert_eq!(it.follow(&on, 31., seen(State::Playing, 9.5), after(1500)), []);
        it.hurry();
        assert_eq!(it.follow(&on, 50., seen(State::Playing, 30.), after(2000)), [Do::Seek(50.)]);

        let paused = it.follow(&off, 60., seen(State::Playing, 50.), after(9000));
        assert_eq!(paused, [Do::Pause, Do::Seek(60.)]);
        assert_eq!(it.follow(&off, 60., seen(State::Paused, 60.2), after(9500)), []);
        // Going to a point would start one that hasn't begun.
        let cued = it.follow(&off, 70., seen(State::Waiting, 60.), after(12_000));
        assert_eq!(cued, [Do::Load { from: 70., plays: false }]);

        let next = party(json!({ "current": { "id": 2, "source": "youtube", "added_by": 7 } }));
        let loads = [Do::Load { from: 0., plays: true }];
        assert_eq!(it.follow(&next, 0., seen(State::Paused, 60.), after(13_000)), loads);
        assert_eq!(it.follow(&next, 0.5, seen(State::Waiting, 0.), after(13_500)), []);
    }

    #[test]
    fn one_that_wont_start_has_to_be_pressed() {
        let begin = Instant::now();
        let on = party(json!({}));
        let still = Seen { state: State::Paused, at: 10., duration: 100. };
        let mut it = Follower::of(1);
        for second in [0, 2, 4] {
            assert!(!it.is_blocked());
            let todo = it.follow(&on, 10., still, begin + Duration::from_secs(second));
            assert_eq!(todo, [Do::Play]);
        }
        assert!(it.is_blocked());
        assert_eq!(it.retry(12.), [Do::Seek(12.), Do::Play]);
        assert!(!it.is_blocked());
        // At its end there's nothing to start: the server goes on to the next.
        let ended = Seen { state: State::Ended, at: 100., duration: 100. };
        assert_eq!(it.follow(&on, 99.8, ended, begin + Duration::from_secs(60)), []);
    }

    #[test]
    fn youtubes_player_is_asked_and_told() {
        let playing = Seen { state: State::Playing, at: 8.1, duration: 19. };
        assert_eq!(youtube::seen("[1,8.1,19]"), Some(playing));
        assert_eq!(youtube::seen("[5,0,null]").unwrap().state, State::Waiting);
        assert_eq!(youtube::seen("null"), None);
        let player = "document.getElementById('movie_player')?.";
        let load = youtube::told(Do::Load { from: 5., plays: false }, "a\"b");
        let given = load.strip_prefix(&format!("{player}cueVideoById?.("));
        let given = given.and_then(|it| it.strip_suffix(')')).unwrap();
        // Which of its fields comes first isn't settled.
        let given: serde_json::Value = serde_json::from_str(given).unwrap();
        assert_eq!(given, serde_json::json!({ "startSeconds": 5.0, "videoId": "a\"b" }));
        assert_eq!(youtube::told(Do::Seek(7.5), "x"), format!("{player}seekTo?.(7.5, true)"));
        assert_eq!(youtube::loud(0), format!("{player}mute?.()"));
        assert_eq!(youtube::loud(40), format!("{player}unMute?.(); {player}setVolume?.(40)"));
        let address = youtube::address("https://y", "x", 12.9, true);
        assert!(
            address.starts_with("https://y/embed/x?") && address.ends_with("start=12&autoplay=1")
        );
    }

    #[test]
    fn times_read_like_a_players() {
        let read = [7.9, 205., 3729., -1.].map(clock);
        assert_eq!(read, ["0:07", "3:25", "1:02:09", "0:00"]);
    }

    #[test]
    fn a_source_is_read() {
        let read = |text| serde_json::from_str::<Source>(text);
        assert!(
            matches!(read(r#"{"type":"file","url":"a"}"#), Ok(Source::File(url)) if url == "a")
        );
        assert!(matches!(read(r#"{"type":"hls","url":"b"}"#), Ok(Source::Hls(url)) if url == "b"));
        assert!(read(r#"{"type":"other","url":"c"}"#).is_err());
    }

    #[test]
    fn only_what_may_come_yet_is_asked_for_again() {
        let failed = |status| Failure { status, ..Failure::odd() };
        for (status, may) in [
            (None, true),
            (Some(403), true),
            (Some(502), true),
            (Some(400), false),
            (Some(409), false),
        ] {
            assert_eq!(may_source_come(&failed(status)), may, "{status:?}");
        }
    }
}
