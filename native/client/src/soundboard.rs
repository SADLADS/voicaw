//! Guilds' soundboards (`voice/soundboard.js`): short sounds that somebody plays to everybody in a voice channel. The server says
//! which, and each app plays the file itself, as loud as whoever hears it wants. The server can read all of it.

use std::time::Duration;

use reqwest::Method;
use serde::Deserialize;
use serde_json::Value;

use crate::server::{Failure, Server};

/// However long the file is.
pub const LONGEST: Duration = Duration::from_millis(5200);

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Sound {
    pub id: i64,
    pub name: String,
    /// As in a message: one there is, or one that somebody added.
    #[serde(default)]
    pub emoji: Option<String>,
    #[serde(default)]
    volume: Option<f32>,
}

impl Sound {
    /// 1 is as loud as the file.
    pub fn volume(&self) -> f32 {
        self.volume.unwrap_or(1.).clamp(0., 1.)
    }

    /// `store`: the address of the server's files.
    pub fn address(&self, store: &str) -> String {
        format!("{store}/sounds/{}", self.id)
    }
}

/// A guild's.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Board {
    #[serde(rename = "id")]
    pub guild: i64,
    pub name: String,
    pub sounds: Vec<Sound>,
}

/// Somebody played one, or came into the channel with it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Played {
    #[serde(rename = "channelId")]
    pub channel: i64,
    #[serde(rename = "userId")]
    pub person: i64,
    /// It's the one they come with.
    #[serde(default)]
    pub join: bool,
    pub sound: Sound,
}

impl Played {
    /// `body`: a `guild_soundboard_play`'s.
    pub fn read(body: &Value) -> Option<Self> {
        Self::deserialize(body).ok()
    }
}

/// Those of an answer or some news. None if it isn't any.
pub fn sounds_of(said: &Value) -> Option<Vec<Sound>> {
    Vec::deserialize(&said["sounds"]).ok()
}

pub async fn ask_sounds(server: &Server, guild: i64) -> Result<Vec<Sound>, Failure> {
    let said: Value = server.get(format!("guilds/{guild}/soundboard")).send().await?;
    Ok(sounds_of(&said).unwrap_or_default())
}

/// Of all their guilds that have some, in the rail's order: any of them can be played anywhere.
pub async fn ask_boards(server: &Server) -> Result<Vec<Board>, Failure> {
    let said: Value = server.get("soundboard/join-sound").send().await?;
    Ok(Vec::deserialize(&said["guilds"]).unwrap_or_default())
}

/// To everybody in the voice channel we're in, us too: it's heard once the server says so.
pub async fn play_sound(
    server: &Server,
    (guild, channel): (i64, i64),
    sound: i64,
) -> Result<(), Failure> {
    let path = format!("guilds/{guild}/channels/{channel}/soundboard/{sound}");
    server.ask(Method::POST, path).done().await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_the_server_says_is_read() {
        let sound = json!({ "id": 7, "guild_id": 2, "name": "horn", "emoji": "📯", "volume": 0.5 });
        let said = json!({
            "type": "guild_soundboard_play", "guildId": 1, "channelId": 3, "userId": 4, "join": true, "sound": sound,
        });
        let played = Played::read(&said).unwrap();
        assert_eq!((played.channel, played.person, played.join), (3, 4, true));
        assert_eq!(played.sound.volume(), 0.5);
        assert_eq!(played.sound.address("https://files"), "https://files/sounds/7");
        // Without an emoji, and as loud as it is.
        let sounds = sounds_of(&json!({ "sounds": [{ "id": 1, "name": "a", "emoji": null }] }));
        assert_eq!(sounds.unwrap()[0].volume(), 1.);
        assert_eq!(sounds_of(&json!({})), None);
    }
}
