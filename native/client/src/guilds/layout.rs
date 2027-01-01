//! A guild as somebody sees it: its roles, and the channels they may see (`layoutFor` in `server/guilds.js`).

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{JoinLog, Levels, each};
use crate::permissions::{ChannelType, Permissions, Role, yes};
use crate::watch_party::MediaServer;

/// What there is of every guild somebody's in, before it's opened.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Guild {
    pub id: i64,
    pub name: String,
    pub owner: i64,
    /// Another one with each picture. 0: it has none.
    #[serde(default)]
    pub icon_version: i64,
    pub created_at: Option<i64>,
}

impl Guild {
    /// What's shown without a picture: "Test Guild" as "TG".
    pub fn initials(&self) -> String {
        // As long as today's, which counts some characters twice.
        const LONGEST: usize = 3;
        let mut length = 0;
        let firsts = self.name.split_whitespace().filter_map(|word| word.chars().next());
        firsts
            .take_while(|first| {
                length += first.len_utf16();
                length <= LONGEST
            })
            .collect()
    }
}

/// Somebody in a voice channel.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "as the server says it")]
pub struct InVoice {
    pub user_id: i64,
    #[serde(default)]
    pub self_mute: bool,
    #[serde(default)]
    pub self_deaf: bool,
    /// They share their screen.
    #[serde(default)]
    pub self_stream: bool,
    #[serde(default)]
    pub self_video: bool,
    /// Whether they may hear the others.
    #[serde(default = "is_so")]
    pub listening: bool,
}

fn is_so() -> bool {
    true
}

/// What's watched together in a voice channel.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Watched {
    pub source: String,
    pub video_id: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub playing: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Channel {
    pub id: i64,
    pub category_id: Option<i64>,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ChannelType,
    pub topic: Option<String>,
    #[serde(default)]
    pub nsfw: bool,
    pub position: i64,
    pub my_permissions: Permissions,
    /// Not everybody sees it.
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub permissions_synced: bool,
    /// Of a voice channel, whoever's in it, as they came.
    #[serde(default)]
    pub voice: Vec<InVoice>,
    /// How many can be in a voice channel. None or 0: as many as come.
    pub user_limit: Option<u64>,
    /// What each microphone in a voice channel sends, in bits a second.
    pub bitrate: Option<u32>,
    /// Where what's said in a voice channel goes through. None: the usual one.
    pub rtc_region: Option<i64>,
    pub watch_party: Option<Watched>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub position: i64,
    pub my_permissions: Permissions,
    #[serde(default)]
    pub private: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Thread {
    pub id: i64,
    /// The channel it's in.
    pub parent_id: i64,
    pub name: String,
    pub owner_id: Option<i64>,
    pub starter_message_id: Option<i64>,
    pub created_at: Option<i64>,
    pub last_activity: Option<i64>,
    #[serde(default)]
    pub message_count: u64,
    #[serde(default, deserialize_with = "yes")]
    pub archived: bool,
    /// Whether they follow it: only then is what's new in it unread.
    #[serde(default, deserialize_with = "yes")]
    pub joined: bool,
    /// What the channel's allow in its threads.
    #[serde(default)]
    pub my_permissions: Permissions,
}

impl Thread {
    /// As an event about it has it: that doesn't say whether they follow it.
    pub fn told(event: &Value) -> Option<Self> {
        Self::deserialize(&event["thread"]).ok()
    }
}

/// When somebody's told of new messages.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    All,
    #[default]
    Mentions,
    None,
}

/// What's in a guild. Only what they may see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub my_permissions: Permissions,
    pub my_role_ids: Vec<i64>,
    pub my_level: Level,
    /// The highest first.
    pub roles: Vec<Role>,
    pub categories: Vec<Category>,
    pub channels: Vec<Channel>,
    /// Those that aren't archived, the one written in last first.
    pub threads: Vec<Thread>,
    pub levels: Levels,
    /// For Watch Together, once somebody has connected one.
    pub media_server: Option<MediaServer>,
    pub join_log: JoinLog,
}

impl Channel {
    /// Whether they may change what other programs can write there with.
    pub fn may_change_webhooks(&self) -> bool {
        matches!(self.kind, ChannelType::Text | ChannelType::Voice)
            && self.my_permissions.has(Permissions::MANAGE_WEBHOOKS)
    }
}

/// Channels that are shown together. Those of no category come first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<'a> {
    pub category: Option<&'a Category>,
    pub channels: Vec<&'a Channel>,
}

impl Layout {
    /// None if it only says what a guild's called.
    pub fn read(guild: &Value) -> Option<Self> {
        guild["categories"].is_array().then(|| Self {
            my_permissions: Permissions::deserialize(&guild["my_permissions"]).unwrap_or_default(),
            my_role_ids: each(&guild["my_role_ids"]),
            my_level: Level::deserialize(&guild["my_notify_level"]).unwrap_or_default(),
            roles: each(&guild["roles"]),
            categories: each(&guild["categories"]),
            channels: each(&guild["channels"]),
            threads: each(&guild["threads"]),
            levels: Levels::deserialize(&guild["levels"]).unwrap_or_default(),
            media_server: MediaServer::deserialize(&guild["media_server"]).ok(),
            join_log: JoinLog::deserialize(&guild["join_log"]).unwrap_or_default(),
        })
    }

    pub fn channel(&self, id: i64) -> Option<&Channel> {
        self.channels.iter().find(|channel| channel.id == id)
    }

    pub fn thread(&self, id: i64) -> Option<&Thread> {
        self.threads.iter().find(|thread| thread.id == id)
    }

    /// The channel, or the one that the thread's in.
    pub(super) fn place_of(&self, channel: i64) -> Option<&Channel> {
        self.channel(self.thread(channel).map_or(channel, |thread| thread.parent_id))
    }

    /// As they're listed.
    pub fn grouped(&self) -> Vec<Group<'_>> {
        let mut channels: Vec<_> = self.channels.iter().collect();
        channels.sort_by_key(|channel| (channel.position, channel.id));
        let mut categories: Vec<_> = self.categories.iter().collect();
        categories.sort_by_key(|category| (category.position, category.id));
        let is_in =
            |channel: &Channel, category: &Category| channel.category_id == Some(category.id);
        let (inside, outside): (Vec<_>, Vec<_>) = channels
            .into_iter()
            .partition(|channel| categories.iter().any(|category| is_in(channel, category)));
        let mut groups = vec![Group { category: None, channels: outside }];
        groups.extend(categories.into_iter().map(|category| Group {
            category: Some(category),
            channels: inside.iter().filter(|it| is_in(it, category)).copied().collect(),
        }));
        groups
    }

    /// Where a guild opens: the channel they were in last, if it's still there, or else the first one to read.
    pub fn first(&self, last: Option<i64>) -> Option<&Channel> {
        let all: Vec<_> = self.grouped().into_iter().flat_map(|group| group.channels).collect();
        let rank = |channel: &&&Channel| match channel.kind {
            _ if Some(channel.id) == last => 3,
            ChannelType::Text => 2,
            ChannelType::List | ChannelType::Doc => 1,
            ChannelType::Voice | ChannelType::Category => 0,
        };
        // The first of those that are alike.
        all.iter().min_by_key(|channel| Reverse(rank(channel))).copied()
    }
}
