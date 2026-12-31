//! Making channels and categories, and changing them (`guild/ChannelDialog.jsx`, `CategoryDialog.jsx`).

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use super::Channel;
use crate::permissions::{ChannelType, Permissions, Role, rank_of};
use crate::server::{Failure, Server};

/// How long the name of a channel or a category may be, and a channel's topic.
pub const LONGEST_CHANNEL_NAME: usize = 100;
pub const LONGEST_TOPIC: usize = 1024;

/// What only voice channels have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceSettings {
    /// What each microphone sends, in bits a second.
    pub bitrate: u32,
    /// 0: as many as come.
    pub user_limit: u64,
    /// None: the usual one.
    pub region: Option<i64>,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self { bitrate: 64_000, user_limit: 0, region: None }
    }
}

impl VoiceSettings {
    pub fn of(channel: &Channel) -> Self {
        let usual = Self::default();
        Self {
            bitrate: channel.bitrate.unwrap_or(usual.bitrate),
            user_limit: channel.user_limit.unwrap_or(usual.user_limit),
            region: channel.rtc_region,
        }
    }

    /// Only what's different.
    fn say_changes(&self, before: &Self, to: &mut Value) {
        if self.bitrate != before.bitrate {
            to["bitrate"] = self.bitrate.into();
        }
        if self.user_limit != before.user_limit {
            to["userLimit"] = self.user_limit.into();
        }
        if self.region != before.region {
            to["rtcRegion"] = self.region.into();
        }
    }
}

/// A channel as somebody fills it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub kind: ChannelType,
    pub topic: String,
    pub category: Option<i64>,
    pub nsfw: bool,
    pub voice: VoiceSettings,
}

impl Draft {
    fn say(&self, nsfw_before: bool, voice_before: &VoiceSettings) -> Value {
        let topic = Some(self.topic.trim()).filter(|topic| !topic.is_empty());
        let mut said = json!({ "name": self.name, "topic": topic, "categoryId": self.category });
        if self.nsfw != nsfw_before {
            said["nsfw"] = self.nsfw.into();
        }
        if self.kind == ChannelType::Voice {
            self.voice.say_changes(voice_before, &mut said);
        }
        said
    }

    /// `only`: the roles that see it. None: everybody does.
    fn made(&self, only: Option<&[i64]>) -> Value {
        let mut said = self.say(false, &VoiceSettings::default());
        said["type"] = json!(self.kind);
        say_private(only, &mut said);
        said
    }

    fn changed(&self, before: &Channel) -> Value {
        self.say(before.nsfw, &VoiceSettings::of(before))
    }
}

fn say_private(only: Option<&[i64]>, to: &mut Value) {
    if let Some(roles) = only {
        (to["private"], to["roleIds"]) = (true.into(), roles.into());
    }
}

/// What the server makes of a channel's name.
pub fn as_channel_name(typed: &str) -> String {
    typed.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

/// The roles somebody with `mine` can let into something: those below theirs.
pub fn roles_below<'a>(
    roles: &'a [Role],
    mine: &[i64],
    is_owner: bool,
) -> impl Iterator<Item = &'a Role> {
    let rank = rank_of(roles, mine, is_owner);
    roles.iter().filter(move |role| !role.is_everyone && role.position < rank)
}

/// What somebody may do about a guild's channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MayMake {
    pub channels: bool,
    /// And say who sees them.
    pub private: bool,
}

impl MayMake {
    pub fn of(mine: Permissions) -> Self {
        Self {
            channels: mine.has(Permissions::MANAGE_CHANNELS),
            private: mine.has(Permissions::MANAGE_ROLES),
        }
    }
}

#[derive(Deserialize)]
struct Made {
    id: i64,
}

/// Gives its id.
pub async fn create_channel(
    server: &Server,
    guild: i64,
    channel: &Draft,
    only: Option<&[i64]>,
) -> Result<i64, Failure> {
    let path = format!("guilds/{guild}/channels");
    let made: Made = server.post(path, &channel.made(only)).send().await?;
    Ok(made.id)
}

pub async fn change_channel(
    server: &Server,
    guild: i64,
    before: &Channel,
    now: &Draft,
) -> Result<(), Failure> {
    let path = format!("guilds/{guild}/channels/{}", before.id);
    server.ask(Method::PATCH, path).with(&now.changed(before)).done().await
}

/// Another as it, right below it, with nothing in it. Gives its id.
pub async fn copy_channel(
    server: &Server,
    guild: i64,
    channel: i64,
    name: &str,
) -> Result<i64, Failure> {
    let path = format!("guilds/{guild}/channels/{channel}/clone");
    let made: Made = server.post(path, &json!({ "name": name })).send().await?;
    Ok(made.id)
}

/// `only`: the roles that see it, and what's made in it. None: everybody does.
pub async fn create_category(
    server: &Server,
    guild: i64,
    name: &str,
    only: Option<&[i64]>,
) -> Result<(), Failure> {
    let mut category = json!({ "name": name });
    say_private(only, &mut category);
    server.post(format!("guilds/{guild}/categories"), &category).done().await
}

pub async fn rename_category(
    server: &Server,
    guild: i64,
    category: i64,
    name: &str,
) -> Result<(), Failure> {
    let path = format!("guilds/{guild}/categories/{category}");
    server.ask(Method::PATCH, path).with(&json!({ "name": name })).done().await
}

/// Where what's said in a voice channel goes through.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Region {
    pub id: i64,
    pub name: String,
    /// An emoji.
    pub flag: Option<String>,
    /// The usual one.
    #[serde(default)]
    pub default: bool,
}

pub async fn ask_regions(server: &Server) -> Result<Vec<Region>, Failure> {
    server.get("voice/regions").send().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(kind: ChannelType) -> Draft {
        Draft {
            name: "Film Club".into(),
            kind,
            topic: "  ".into(),
            category: Some(4),
            nsfw: false,
            voice: VoiceSettings::default(),
        }
    }

    #[test]
    fn says_only_what_is_not_as_usual() {
        let text = draft(ChannelType::Text);
        let usual = json!({ "name": "Film Club", "type": "text", "topic": null, "categoryId": 4 });
        assert_eq!(text.made(None), usual);
        let voice = VoiceSettings { bitrate: 96_000, user_limit: 5, region: Some(2) };
        // It was a voice channel for a while.
        let list = Draft { nsfw: true, topic: " Films ".into(), voice, ..draft(ChannelType::List) };
        assert_eq!(
            list.made(Some(&[7])),
            json!({
                "name": "Film Club", "type": "list", "topic": "Films", "categoryId": 4, "nsfw": true,
                "private": true, "roleIds": [7],
            })
        );
        assert_eq!(
            Draft { voice, category: None, ..draft(ChannelType::Voice) }.made(None),
            json!({
                "name": "Film Club", "type": "voice", "topic": null, "categoryId": null,
                "bitrate": 96_000, "userLimit": 5, "rtcRegion": 2,
            })
        );
    }

    #[test]
    fn says_only_what_is_changed() {
        let before: Channel = serde_json::from_value(json!({
            "id": 9, "category_id": null, "name": "lounge", "type": "voice", "topic": null, "nsfw": true,
            "position": 0, "my_permissions": 0, "bitrate": 96_000, "user_limit": 5, "rtc_region": 2,
        }))
        .unwrap();
        let mut now = Draft {
            name: "lounge".into(),
            nsfw: true,
            voice: VoiceSettings::of(&before),
            ..draft(ChannelType::Voice)
        };
        let same = json!({ "name": "lounge", "topic": null, "categoryId": 4 });
        assert_eq!(now.changed(&before), same);
        (now.nsfw, now.voice.region, now.voice.user_limit) = (false, None, 0);
        let changed = json!({
            "name": "lounge", "topic": null, "categoryId": 4, "nsfw": false, "userLimit": 0, "rtcRegion": null,
        });
        assert_eq!(now.changed(&before), changed);
    }

    #[test]
    fn a_name_is_as_the_server_has_it() {
        assert_eq!(as_channel_name("  Film   Club\t2 "), "film-club-2");
        assert_eq!(as_channel_name(" \n "), "");
    }

    #[test]
    fn only_lower_roles_can_be_let_in() {
        let role = |id: i64, position: i64| -> Role {
            let role = json!({ "id": id, "name": "", "position": position, "color": null,
                "permissions": 0, "is_everyone": position == 0 });
            serde_json::from_value(role).unwrap()
        };
        let roles = [role(3, 2), role(2, 1), role(1, 0)];
        let ids = |mine: &[i64], is_owner| -> Vec<i64> {
            roles_below(&roles, mine, is_owner).map(|role| role.id).collect()
        };
        assert_eq!(ids(&[3], false), [2]);
        assert_eq!(ids(&[], false), [0; 0]);
        assert_eq!(ids(&[], true), [3, 2]);
    }
}
