//! Who's in a guild, as they're listed beside a channel (`MemberList.jsx`, `groupMembers`), what they earned there
//! (`utils/levels.js`), and what somebody may do with them (`guildItems` in `utils/personMenu.js`).

use serde::Deserialize;

use super::{Guilds, Member};
use crate::directory::{Directory, Status};
use crate::permissions::{Permissions, Role, rank_of, roles_of};
use crate::suggestions::alphabetical;

/// What members of a guild earn. What it's called is empty where the guild has no words of its own.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Levels {
    pub enabled: bool,
    /// With 1, only levels are spoken of.
    pub xp_per_level: u64,
    pub xp_name: String,
    pub level_name: String,
    pub level_short: String,
    pub show_in_member_list: bool,
}

impl Levels {
    pub fn level_of(&self, xp: u64) -> u64 {
        xp / self.xp_per_level.max(1)
    }

    /// Not when one of what's earned is a level.
    pub fn shows_xp(&self) -> bool {
        self.xp_per_level > 1
    }

    /// How much of the next level they have, of [`Self::xp_per_level`].
    pub fn into_level(&self, xp: u64) -> u64 {
        xp % self.xp_per_level.max(1)
    }
}

/// For small places: 999, 1.2k, 12k, 100k, 1m. Never more than it is.
pub fn compact(count: u64) -> String {
    const UNITS: [(u64, char); 4] =
        [(1_000_000_000_000, 't'), (1_000_000_000, 'b'), (1_000_000, 'm'), (1_000, 'k')];
    let Some((unit, letter)) = UNITS.into_iter().find(|(unit, _)| count >= *unit) else {
        return count.to_string();
    };
    match (count / unit, count % unit * 10 / unit) {
        (whole @ ..10, tenth @ 1..) => format!("{whole}.{tenth}{letter}"),
        (whole, _) => format!("{whole}{letter}"),
    }
}

/// Why some are listed together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Together {
    /// It's their highest role of those that are shown by themselves: what it's called.
    Role(String),
    Online,
    Offline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub why: Together,
    /// By their names.
    pub people: Vec<i64>,
}

/// Somebody's roles on their card, the highest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    /// Each with whether it can be taken away.
    pub has: Vec<(Role, bool)>,
    /// Whether whoever's logged in may change them at all, and what they can give.
    pub may_change: bool,
    pub to_give: Vec<Role>,
}

/// What can be done with a member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    MakeOwner,
    Kick,
    Ban,
}

impl Guilds {
    /// Everybody who's in it.
    pub fn members(&self, guild: i64) -> impl Iterator<Item = i64> {
        self.members.get(&guild).into_iter().flat_map(|all| all.keys().copied())
    }

    pub fn member(&self, guild: i64, person: i64) -> Option<&Member> {
        self.members.get(&guild)?.get(&person)
    }

    /// Those who see the channel. `directory`: what they're called, and whether they're here.
    pub fn listed(&self, guild: i64, channel: i64, directory: &Directory) -> Vec<Listed> {
        let Some(layout) = self.layout(guild) else { return Vec::new() };
        let apart: Vec<&Role> =
            layout.roles.iter().filter(|role| role.hoist && !role.is_everyone).collect();
        let whys = apart.iter().map(|role| Together::Role(role.name.clone()));
        let whys = whys.chain([Together::Online, Together::Offline]);
        let mut all: Vec<_> = whys.map(|why| Listed { why, people: Vec::new() }).collect();
        let (online, offline) = (apart.len(), apart.len() + 1);
        for person in self.people(guild, channel) {
            let roles = self.member(guild, person).map_or(&[][..], |member| &member.role_ids);
            let place = match directory.status(person) {
                Status::Offline => offline,
                _ => apart.iter().position(|role| roles.contains(&role.id)).unwrap_or(online),
            };
            all[place].people.push(person);
        }
        all.retain(|listed| !listed.people.is_empty());
        for listed in &mut all {
            listed.people.sort_by_cached_key(|person| alphabetical(directory.name(*person)));
        }
        all
    }

    /// Their level, if it's shown beside their name. Not the first, which everybody has.
    pub fn shown_level(&self, guild: i64, person: i64) -> Option<u64> {
        let levels = &self.layout(guild)?.levels;
        let level = levels.level_of(self.member(guild, person)?.xp);
        (levels.enabled && levels.show_in_member_list && level > 0).then_some(level)
    }

    /// Their roles there, the highest first.
    pub fn roles_of(&self, guild: i64, person: i64) -> impl Iterator<Item = &Role> {
        let ids = self.member(guild, person).map_or(&[][..], |member| &member.role_ids);
        roles_of(self.layout(guild).map_or(&[][..], |layout| &layout.roles), ids)
    }

    fn rank(&self, guild: i64, person: i64) -> i64 {
        let is_owner = self.guild(guild).is_some_and(|it| it.owner == person);
        let ids = self.member(guild, person).map_or(&[][..], |member| &member.role_ids);
        rank_of(self.layout(guild).map_or(&[][..], |layout| &layout.roles), ids, is_owner)
    }

    /// How high whoever's logged in is.
    pub fn my_rank(&self, guild: i64) -> i64 {
        let is_owner = self.guild(guild).is_some_and(|it| it.owner == self.me);
        let layout = self.layout(guild);
        layout.map_or(0, |layout| rank_of(&layout.roles, &layout.my_role_ids, is_owner))
    }

    /// Whether whoever's logged in is above them.
    fn outranks(&self, guild: i64, person: i64) -> bool {
        self.rank(guild, self.me) > self.rank(guild, person)
    }

    pub fn roles_on_card(&self, guild: i64, person: i64) -> Roles {
        let Some(layout) = self.layout(guild) else { return Roles::default() };
        let mine = self.rank(guild, self.me);
        let may_change = layout.my_permissions.has(Permissions::MANAGE_ROLES)
            && (person == self.me || self.outranks(guild, person));
        // A bot's own stays with it.
        let is_ours = |role: &Role| may_change && role.position < mine && role.bot_id.is_none();
        let has: Vec<_> =
            self.roles_of(guild, person).map(|role| (role.clone(), is_ours(role))).collect();
        let is_new = |role: &&Role| !has.iter().any(|(one, _)| one.id == role.id);
        let all = layout.roles.iter().filter(|role| !role.is_everyone && is_ours(role));
        let to_give = all.filter(is_new).cloned().collect();
        Roles { has, may_change, to_give }
    }

    /// Whether whoever's logged in may change what others earned.
    pub fn may_change_levels(&self, guild: i64) -> bool {
        self.layout(guild).is_some_and(|it| it.my_permissions.has(Permissions::MANAGE_LEVELS))
    }

    /// What whoever's logged in may do with somebody there.
    pub fn deeds(&self, guild: i64, person: i64, is_bot: bool) -> Vec<Deed> {
        let (Some(it), Some(layout)) = (self.guild(guild), self.layout(guild)) else {
            return Vec::new();
        };
        if person == self.me || self.member(guild, person).is_none() {
            return Vec::new();
        }
        let is_above = self.outranks(guild, person);
        let may = |what| is_above && layout.my_permissions.has(what);
        let all = [
            (Deed::MakeOwner, it.owner == self.me && !is_bot),
            (Deed::Kick, may(Permissions::KICK_MEMBERS)),
            (Deed::Ban, may(Permissions::BAN_MEMBERS)),
        ];
        all.into_iter().filter_map(|(deed, may)| may.then_some(deed)).collect()
    }
}
