//! What Guild Settings asks and changes (`services/guildService.js`). What comes of a change is told to everybody in the guild.

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::attachment::{NotSent, put_picture};
use crate::server::{Failure, Server};

pub const LONGEST_GUILD_NAME: usize = 100;
pub const LONGEST_VANITY_CODE: usize = 32;

/// Where it's said who joined.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct JoinLog {
    /// None: nowhere.
    pub channel_id: Option<i64>,
    /// Who left, too.
    pub leaves: bool,
}

/// One thing that's different.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildChange {
    Name(String),
    NoIcon,
    JoinsIn(Option<i64>),
    SaysWhoLeft(bool),
}

impl GuildChange {
    fn said(&self) -> Value {
        match self {
            Self::Name(name) => json!({ "name": name }),
            Self::NoIcon => json!({ "icon": null }),
            Self::JoinsIn(channel) => json!({ "joinLog": { "channelId": channel } }),
            Self::SaysWhoLeft(leaves) => json!({ "joinLog": { "leaves": leaves } }),
        }
    }
}

async fn change(server: &Server, guild: i64, said: &Value) -> Result<(), Failure> {
    server.ask(Method::PATCH, format!("guilds/{guild}")).with(said).done().await
}

pub async fn change_guild(server: &Server, guild: i64, to: &GuildChange) -> Result<(), Failure> {
    change(server, guild, &to.said()).await
}

/// Another picture for a guild.
#[derive(Clone)]
pub enum GuildIcon {
    /// A WebP file, already cut out.
    Cut(Vec<u8>),
    /// All of a GIF, which the server cuts for it to go on moving: from where, and how large, in parts of it.
    Moving(Vec<u8>, [f32; 4]),
}

#[derive(Deserialize)]
struct Room {
    url: String,
}

pub async fn set_guild_icon(server: &Server, guild: i64, icon: GuildIcon) -> Result<(), NotSent> {
    let (kind, file, part) = match icon {
        GuildIcon::Cut(file) => ("image/webp", file, None),
        GuildIcon::Moving(file, part) => ("image/gif", file, Some(part)),
    };
    let size = file.len();
    let ask = server.get(format!("upload_guild_icon?guildId={guild}&type={kind}&size={size}"));
    let room: Room = ask.send().await.map_err(NotSent::Server)?;
    put_picture(room.url, file, kind).await?;
    let mut said = json!({ "iconUploaded": true });
    if let Some([x, y, width, height]) = part {
        said["iconCrop"] = json!({ "x": x, "y": y, "width": width, "height": height });
    }
    change(server, guild, &said).await.map_err(NotSent::Server)
}

/// With everything in it. Only its owner can.
pub async fn delete_guild(server: &Server, guild: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("guilds/{guild}")).done().await
}

/// The link its owner chose, and how many came by it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Vanity {
    /// None: there's none.
    pub code: Option<String>,
    #[serde(default)]
    pub uses: u64,
}

pub async fn ask_vanity(server: &Server, guild: i64) -> Result<Vanity, Failure> {
    server.get(format!("guilds/{guild}/vanity-url")).send().await
}

/// `code`: none takes it away. Gives it as it is then.
pub async fn set_vanity(
    server: &Server,
    guild: i64,
    code: Option<&str>,
) -> Result<Vanity, Failure> {
    let ask = server.ask(Method::PUT, format!("guilds/{guild}/vanity-url"));
    ask.with(&json!({ "code": code })).send().await
}

/// One that can still be used.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ActiveInvite {
    pub code: String,
    pub creator_username: String,
    /// In seconds. None: never.
    pub expires_at: Option<i64>,
    /// None: any number.
    pub max_uses: Option<u64>,
    pub uses: u64,
}

pub async fn ask_invites(server: &Server, guild: i64) -> Result<Vec<ActiveInvite>, Failure> {
    server.get(format!("guilds/{guild}/invites")).send().await
}

pub async fn revoke_invite(server: &Server, code: &str) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("invites/{code}")).done().await
}

/// Somebody who can't come back.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Banned {
    pub id: i64,
    pub username: String,
}

pub async fn ask_bans(server: &Server, guild: i64) -> Result<Vec<Banned>, Failure> {
    server.get(format!("guilds/{guild}/bans")).send().await
}

pub async fn unban(server: &Server, guild: i64, person: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("guilds/{guild}/bans/{person}")).done().await
}
