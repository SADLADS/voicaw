//! What a message can name of guilds: who and what is mentioned (`GuildView.jsx`, `ChannelMentionContext`), and their own
//! emoji (`emoji/customEmoji.js`).

use std::collections::HashSet;

use serde_json::Value;

use super::{After, Channel, Emoji, Guild, Guilds, each};
use crate::emoji::Added;
use crate::permissions::Permissions;
use crate::suggestions::{self, Mentionable};
use crate::theme::Colour;

/// What changes who sees a channel.
const CHANGES_WHO: [&str; 4] =
    ["guild_update", "guild_member_add", "guild_member_remove", "guild_member_update"];

impl Guilds {
    /// The server's answer to [`ask_viewers`](super::ask_viewers), of a channel that's open.
    pub fn take_viewers(&mut self, guild: i64, channel: i64, answer: &Value) {
        if self.open.contains(&channel) {
            self.viewers = Some((guild, channel, each(answer).into_iter().collect()));
        }
    }

    /// Those who see a channel. None until it's known.
    pub fn viewers(&self, channel: i64) -> Option<&HashSet<i64>> {
        self.viewers.as_ref().filter(|(_, of, _)| *of == channel).map(|(.., who)| who)
    }

    /// Who sees the open channel may be others now.
    pub(super) fn viewers_after(&self, kind: &str, body: &Value) -> Option<After> {
        let (guild, channel, _) = self.viewers.as_ref()?;
        let of = body["guildId"].as_i64().or_else(|| body["guild"]["id"].as_i64());
        let is_other =
            kind == "presence_snapshot" || CHANGES_WHO.contains(&kind) && of == Some(*guild);
        is_other.then_some(After::AskViewers(*guild, *channel))
    }

    /// A channel of any guild that was opened, and which one that is.
    pub fn channel(&self, id: i64) -> Option<(i64, &Channel)> {
        self.layouts.iter().find_map(|(guild, layout)| Some((*guild, layout.channel(id)?)))
    }

    /// Who's offered in a channel: the ids of those who see it, or of all members until that's known.
    pub fn people(&self, guild: i64, channel: i64) -> Vec<i64> {
        let Some(members) = self.members.get(&guild) else { return Vec::new() };
        let viewers = self.viewers(channel);
        let is_there = |id: &i64| viewers.is_none_or(|viewers| viewers.contains(id));
        let mut all: Vec<_> = members.keys().copied().filter(is_there).collect();
        all.sort_unstable();
        all
    }

    /// The roles they may mention, whether they may mention everybody, and the channels, as they're listed. No people.
    pub fn mentionable(&self, guild: i64) -> Mentionable {
        let Some(layout) = self.layout(guild) else { return Mentionable::default() };
        let everyone = layout.my_permissions.has(Permissions::MENTION_EVERYONE);
        let roles =
            layout.roles.iter().filter(|it| !it.is_everyone && (it.mentionable || everyone));
        let roles = roles.map(|role| suggestions::Role {
            id: role.id.to_string(),
            name: role.name.clone(),
            colour: role.color.map(Colour::solid),
        });
        let channels = layout.grouped().into_iter().flat_map(|group| {
            let category = group.category.map(|it| it.name.clone());
            group.channels.into_iter().map(move |channel| suggestions::Channel {
                id: channel.id.to_string(),
                name: channel.name.clone(),
                category: category.clone(),
                is_private: channel.private,
            })
        });
        let (roles, channels) = (roles.collect(), channels.collect());
        Mentionable { people: Vec::new(), roles, everyone, channels }
    }

    /// The guilds that have some of their own, in the rail's order.
    pub fn with_emoji(&self) -> impl Iterator<Item = (&Guild, &[Emoji])> {
        let all = self.all().iter().map(|guild| (guild, self.emoji(guild.id)));
        all.filter(|(_, emoji)| !emoji.is_empty())
    }

    fn all_emoji(&self) -> impl Iterator<Item = Added> {
        self.with_emoji().flat_map(|(guild, all)| all.iter().map(|one| one.of(guild)))
    }

    pub fn emoji_by_id(&self, id: &str) -> Option<Added> {
        self.all_emoji().find(|one| one.id == id)
    }

    /// The first, if several guilds have one.
    pub fn emoji_named(&self, name: &str) -> Option<Added> {
        self.all_emoji().find(|one| one.name == name)
    }

    /// The best first: those called so, then those that start with it, then those that have it in them.
    pub fn find_emoji(&self, wanted: &str, most: usize) -> Vec<Added> {
        let wanted = wanted.to_lowercase();
        let wanted = wanted.strip_prefix(':').unwrap_or(&wanted);
        let wanted = wanted.strip_suffix(':').unwrap_or(wanted);
        let wanted = wanted.split_whitespace().collect::<Vec<_>>().join("_");
        if wanted.is_empty() {
            return Vec::new();
        }
        let rank = |one: Added| {
            let name = one.name.to_lowercase();
            Some((if name == wanted { 0 } else { name.find(&wanted)?.min(1) + 1 }, one))
        };
        let mut found: Vec<_> = self.all_emoji().filter_map(rank).collect();
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().take(most).map(|(_, one)| one).collect()
    }
}

impl Emoji {
    pub fn of(&self, guild: &Guild) -> Added {
        Added { id: self.id.to_string(), name: self.name.clone(), guild: guild.name.clone() }
    }
}
