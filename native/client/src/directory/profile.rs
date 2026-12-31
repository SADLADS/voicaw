//! What's known of somebody: what they call themselves, whether they're here, and what they're doing (`utils/profiles.js`,
//! `utils/presence.js`, `utils/activities.js`).

use serde::Deserialize;
use serde_json::Value;

use crate::i18n::{Language, Piece};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub username: String,
    pub display_name: Option<String>,
    pub custom_status: Option<String>,
    pub custom_status_emoji: Option<String>,
    pub bio: Option<String>,
    /// Which picture is theirs: another one each time they change it.
    pub avatar: Option<String>,
    pub banner: Option<String>,
    /// 0xRRGGBB.
    pub banner_color: Option<i64>,
    pub deleted_at: Option<i64>,
    pub is_bot: bool,
}

impl Profile {
    /// Whatever the server says of them. What it leaves out stays.
    pub(super) fn merge(&mut self, said: &Value) {
        let text = |value: &Value| {
            value.as_str().filter(|text| !text.is_empty()).map(std::borrow::ToOwned::to_owned)
        };
        if let Some(name) = said.get("username").and_then(Value::as_str) {
            name.clone_into(&mut self.username);
        }
        for (field, name) in [
            (&mut self.display_name, "display_name"),
            (&mut self.custom_status, "custom_status"),
            (&mut self.custom_status_emoji, "custom_status_emoji"),
            (&mut self.bio, "bio"),
            (&mut self.avatar, "avatar"),
            (&mut self.banner, "banner"),
        ] {
            if let Some(value) = said.get(name) {
                *field = text(value);
            }
        }
        for (field, name) in
            [(&mut self.banner_color, "banner_color"), (&mut self.deleted_at, "deleted_at")]
        {
            if let Some(value) = said.get(name) {
                *field = value.as_i64();
            }
        }
        if let Some(bot) = said.get("bot") {
            // SQLite has no booleans.
            self.is_bot = bot.as_bool().unwrap_or_else(|| bot.as_i64().is_some_and(|bot| bot != 0));
        }
    }

    pub fn name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.username)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Online,
    /// Only on a phone.
    Mobile,
    /// Connected, but away.
    Idle,
    /// Or one that's newer than this app.
    #[default]
    #[serde(other)]
    Offline,
}

/// "Playing Hades". Bots have them too.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// None for a game that nobody could name.
    pub name: Option<String>,
    /// 0 playing, 1 streaming, 2 listening, 3 watching, 4 a bot's own words, 5 competing.
    #[serde(rename = "type", default)]
    pub kind: i64,
    pub details: Option<String>,
    pub state: Option<String>,
    /// In milliseconds.
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub party_size: Option<i64>,
    pub party_max: Option<i64>,
    pub image: Option<String>,
    pub image_text: Option<String>,
    /// `playing` or `paused`, of a player: on the picture's corner. And what's said of it.
    pub small_icon: Option<String>,
    pub small_text: Option<String>,
    /// Which of `name`, `details` and `state` says it all in one line.
    pub status_shows: Option<String>,
}

/// "1:02:03", or "4:05".
fn clock(milliseconds: i64) -> String {
    let all = milliseconds.max(0) / 1000;
    match (all / 3600, all % 3600 / 60, all % 60) {
        (0, minutes, seconds) => format!("{minutes}:{seconds:02}"),
        (hours, minutes, seconds) => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

impl Activity {
    /// Over it on a card. None for a bot's own words, which are all there is of it.
    pub fn heading(&self) -> Option<&'static str> {
        match self.kind {
            1 => Some("activities.headingStreaming"),
            2 => Some("activities.headingListening"),
            3 => Some("activities.headingWatching"),
            4 => None,
            5 => Some("activities.headingCompeting"),
            _ => Some("activities.headingPlaying"),
        }
    }

    /// "12:34 elapsed" or "3:00 left". `now`: in milliseconds.
    pub fn time(&self, now: i64, language: Language) -> Option<String> {
        let (key, time) = match (self.end, self.start) {
            (Some(end), _) if end > now => ("activities.left", end - now),
            (_, Some(start)) if start != 0 && start <= now => ("activities.elapsed", now - start),
            _ => return None,
        };
        Some(language.text(key, &[("time", &clock(time))]))
    }

    /// "In a match (2 of 4)".
    pub fn state_and_party(&self, language: Language) -> Option<String> {
        let party = self.party_max.filter(|max| *max != 0).map(|max| {
            let size = self.party_size.unwrap_or_default();
            language.text("activities.party", &[("size", &size), ("max", &max)])
        });
        let state = self.state.clone().filter(|state| !state.is_empty());
        let all: Vec<_> = state.into_iter().chain(party).collect();
        (!all.is_empty()).then(|| all.join(" "))
    }

    pub fn called(&self, language: Language) -> &str {
        let unnamed = || language.plain("activities.unknownGame").unwrap_or_default();
        self.name.as_deref().filter(|name| !name.is_empty()).unwrap_or_else(unnamed)
    }

    /// "Playing <b>Hades</b>", or what they chose to say instead.
    pub fn line(&self, language: Language) -> Vec<Piece> {
        let bold = |text: &str| vec![Piece { tag: Some("b"), text: text.to_owned() }];
        let chosen = match self.status_shows.as_deref() {
            Some("name") => &self.name,
            Some("details") => &self.details,
            Some("state") => &self.state,
            _ => &None,
        };
        if let Some(chosen) = chosen.as_deref().filter(|chosen| !chosen.is_empty()) {
            return bold(chosen);
        }
        let key = match self.kind {
            1 => "activities.streaming",
            2 => "activities.listening",
            3 => "activities.watching",
            4 => {
                let text = self.state.clone().unwrap_or_default();
                return vec![Piece { tag: None, text }];
            }
            5 => "activities.competing",
            _ => "activities.playing",
        };
        language.pieces(key, None, &[("name", &self.called(language))])
    }
}
