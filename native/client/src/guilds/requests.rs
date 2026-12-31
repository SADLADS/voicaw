//! What's asked of the server about guilds, and changed there (`services/guildService.js`).

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use super::rail::Folder;
use super::{Deed, Level, List, Muted, Thread};
use crate::server::{Failure, Server};

impl List {
    fn path(self) -> &'static str {
        match self {
            Self::Guilds => "guilds",
            Self::Folders => "guild-folders",
            Self::Unread => "guild-unread",
            Self::ChannelMutes => "channel-mutes",
            Self::CategoryMutes => "category-mutes",
            Self::GuildMutes => "guild-mutes",
            Self::Levels => "channel-notifications",
            Self::Emoji => "emojis",
        }
    }

    /// Nothing's kept of it on the device: guilds can't be read while the server can't be reached.
    pub async fn ask(self, server: &Server) -> Result<Value, Failure> {
        server.get(self.path()).send().await
    }
}

/// With what's in it, for [`Guilds::put`](super::Guilds::put).
pub async fn ask_guild(server: &Server, guild: i64) -> Result<Value, Failure> {
    server.get(format!("guilds/{guild}")).send().await
}

/// For [`Guilds::take_members`](super::Guilds::take_members), and with what they're called and look like.
pub async fn ask_members(server: &Server, guild: i64) -> Result<Value, Failure> {
    server.get(format!("guilds/{guild}/members")).send().await
}

/// The ids of those who see a channel, for [`Guilds::take_viewers`](super::Guilds::take_viewers).
pub async fn ask_viewers(server: &Server, channel: i64) -> Result<Value, Failure> {
    server.get(format!("channels/{channel}/members")).send().await
}

/// As [`Guilds::set_rail`](super::Guilds::set_rail) gives it. Their other devices follow.
pub async fn save_rail(server: &Server, guilds: &[i64], folders: &[Folder]) -> Result<(), Failure> {
    let body = json!({ "guildIds": guilds, "folders": folders });
    server.ask(Method::PUT, "guilds-order").with(&body).done().await
}

/// Made with its first channels, for [`Guilds::put`](super::Guilds::put).
pub async fn create_guild(server: &Server, name: &str) -> Result<Value, Failure> {
    server.post("guilds", &json!({ "name": name })).send().await
}

/// `code`: as [`invite_code`](crate::server::invite_code) finds it. Gives the guild, as [`create_guild`] does.
pub async fn accept_invite(server: &Server, code: &str) -> Result<Value, Failure> {
    server.ask(Method::POST, format!("invites/{code}")).send().await
}

pub async fn leave_guild(server: &Server, guild: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("guilds/{guild}/members/me")).done().await
}

/// The server tells everybody there what came of it.
pub async fn do_deed(server: &Server, guild: i64, person: i64, deed: Deed) -> Result<(), Failure> {
    let ask = match deed {
        Deed::MakeOwner => {
            server.post(format!("guilds/{guild}/transfer"), &json!({ "userId": person }))
        }
        Deed::Kick => server.ask(Method::DELETE, format!("guilds/{guild}/members/{person}")),
        Deed::Ban => server.ask(Method::PUT, format!("guilds/{guild}/bans/{person}")),
    };
    ask.done().await
}

/// To another of its voice channels. Their own app goes there by itself.
pub async fn move_person(
    server: &Server,
    guild: i64,
    person: i64,
    channel: i64,
) -> Result<(), Failure> {
    let ask = server.ask(Method::PUT, format!("guilds/{guild}/voice/members/{person}"));
    ask.with(&json!({ "channelId": channel })).done().await
}

/// All that's in these channels and threads is read.
pub async fn mark_read(server: &Server, channels: &[i64]) -> Result<(), Failure> {
    let read = |channel: &i64| {
        let path = format!("channels/{channel}/read");
        server.post(path, &json!({ "latest": true })).done()
    };
    futures::future::try_join_all(channels.iter().map(read)).await.map(drop)
}

/// Mutes it for `Some` seconds, or until it's taken back if there are none. None: not muted any more. The answer is for
/// [`Guilds::take_mute`](super::Guilds::take_mute). `guild`: the one it's in.
pub async fn set_mute(
    server: &Server,
    guild: i64,
    what: Muted,
    muting: Option<Option<u32>>,
) -> Result<Value, Failure> {
    let path = match what {
        Muted::Channel(channel) => format!("channels/{channel}/mute"),
        Muted::Category(category) => format!("guilds/{guild}/categories/{category}/mute"),
        Muted::Guild(guild) => format!("guilds/{guild}/mute"),
    };
    match muting {
        Some(seconds) => {
            server.ask(Method::PUT, path).with(&json!({ "duration": seconds })).send().await
        }
        None => server.ask(Method::DELETE, path).send().await,
    }
}

/// None: as the guild's. The answer is for [`Guilds::take_level`](super::Guilds::take_level).
pub async fn set_channel_level(
    server: &Server,
    channel: i64,
    level: Option<Level>,
) -> Result<Value, Failure> {
    let path = format!("channels/{channel}/notifications");
    server.ask(Method::PUT, path).with(&json!({ "level": level })).send().await
}

/// With all that's in it.
pub async fn delete_channel(server: &Server, guild: i64, channel: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("guilds/{guild}/channels/{channel}")).done().await
}

/// Its channels stay, in none.
pub async fn delete_category(server: &Server, guild: i64, category: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("guilds/{guild}/categories/{category}")).done().await
}

/// Theirs, for every channel there without its own. Gives the guild, for [`Guilds::put`](super::Guilds::put).
pub async fn set_guild_level(server: &Server, guild: i64, level: Level) -> Result<Value, Failure> {
    let path = format!("guilds/{guild}/notifications");
    server.ask(Method::PUT, path).with(&json!({ "level": level })).done().await?;
    ask_guild(server, guild).await
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Invite {
    pub code: String,
    /// In seconds. None: never.
    pub expires_at: Option<i64>,
    /// None: any number.
    pub max_uses: Option<u32>,
}

/// `max_age`: in seconds. 0 of either: without an end.
pub async fn create_invite(
    server: &Server,
    guild: i64,
    max_age: u32,
    max_uses: u32,
) -> Result<Invite, Failure> {
    let body = json!({ "maxAge": max_age, "maxUses": max_uses });
    server.post(format!("guilds/{guild}/invites"), &body).send().await
}

/// The code its owner chose for it, if they did.
pub async fn vanity_code(server: &Server, guild: i64) -> Result<Option<String>, Failure> {
    let answer: Value = server.get(format!("guilds/{guild}/vanity-url")).send().await?;
    Ok(answer["code"].as_str().map(str::to_owned))
}

/// What somebody earned, and how many have more.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct Earned {
    pub xp: u64,
    /// None: nothing yet.
    pub rank: Option<u64>,
}

pub async fn ask_earned(server: &Server, guild: i64, person: i64) -> Result<Earned, Failure> {
    server.get(format!("guilds/{guild}/levels/members/{person}")).send().await
}

/// How what somebody earned is changed: in levels or not, and by adding to it or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub adds: bool,
    pub in_levels: bool,
    /// Below 0 only to take some away.
    pub amount: i64,
}

pub async fn change_earned(
    server: &Server,
    guild: i64,
    person: i64,
    change: Change,
) -> Result<(), Failure> {
    let what = match (change.adds, change.in_levels) {
        (false, true) => "level",
        (false, false) => "xp",
        (true, true) => "addLevels",
        (true, false) => "addXp",
    };
    let path = format!("guilds/{guild}/levels/members/{person}");
    server.ask(Method::PATCH, path).with(&json!({ what: change.amount })).done().await
}

/// All that they have from now on.
pub async fn set_roles(
    server: &Server,
    guild: i64,
    person: i64,
    roles: &[i64],
) -> Result<(), Failure> {
    let path = format!("guilds/{guild}/members/{person}/roles");
    server.ask(Method::PUT, path).with(&json!({ "roleIds": roles })).done().await
}

/// How long a thread's name may be.
pub const LONGEST_THREAD_NAME: usize = 100;

/// From one of the channel's messages, or by itself.
pub async fn create_thread(
    server: &Server,
    channel: i64,
    name: &str,
    message: Option<i64>,
) -> Result<Thread, Failure> {
    let body = json!({ "name": name, "messageId": message });
    server.post(format!("channels/{channel}/threads"), &body).send().await
}

/// All of a channel's, archived or not: the one written in last first.
pub async fn ask_threads(server: &Server, channel: i64) -> Result<Vec<Thread>, Failure> {
    server.get(format!("channels/{channel}/threads")).send().await
}

pub async fn rename_thread(server: &Server, thread: i64, name: &str) -> Result<Thread, Failure> {
    change_thread(server, thread, &json!({ "name": name })).await
}

/// Or back from there.
pub async fn archive_thread(
    server: &Server,
    thread: i64,
    is_archived: bool,
) -> Result<Thread, Failure> {
    change_thread(server, thread, &json!({ "archived": is_archived })).await
}

async fn change_thread(server: &Server, thread: i64, change: &Value) -> Result<Thread, Failure> {
    server.ask(Method::PATCH, format!("threads/{thread}")).with(change).send().await
}

/// With all that's in it.
pub async fn delete_thread(server: &Server, thread: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("threads/{thread}")).done().await
}

/// Follows it, or not any more. The server tells their devices.
pub async fn follow_thread(server: &Server, thread: i64, follows: bool) -> Result<(), Failure> {
    let method = if follows { Method::PUT } else { Method::DELETE };
    server.ask(method, format!("threads/{thread}/member")).done().await
}
