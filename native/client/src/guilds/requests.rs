//! What's asked of the server about guilds, and changed there (`services/guildService.js`).

use reqwest::Method;
use serde_json::{Value, json};

use super::List;
use super::rail::Folder;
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

/// As [`Guilds::set_rail`](super::Guilds::set_rail) gives it. Their other devices follow.
pub async fn save_rail(server: &Server, guilds: &[i64], folders: &[Folder]) -> Result<(), Failure> {
    let body = json!({ "guildIds": guilds, "folders": folders });
    server.ask(Method::PUT, "guilds-order").with(&body).done().await
}
