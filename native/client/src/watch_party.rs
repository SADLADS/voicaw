//! Watch Together (`voice/watchParty.js`, `hooks/useWatchPartySync.js`): everybody in a voice channel sees the same video at
//! the same point. The server keeps what's on and where it was when; each app works out where it is now, and has its own
//! player follow. The server can read all of it.

use std::time::{Duration, Instant};

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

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
    pub added_by: Option<i64>,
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
        let given = r#"{"startSeconds":5.0,"videoId":"a\"b"}"#;
        assert_eq!(load, format!("{player}cueVideoById?.({given})"));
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
}
