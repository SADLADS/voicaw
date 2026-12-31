//! Who may do what in one channel, or in a category's (`guild/ChannelPermissions.jsx`).

use reqwest::Method;
use serde::Deserialize;
use serde_json::json;

use crate::permissions::{Override, Role, Target, are_same};
use crate::server::{Failure, Server};

/// What they're for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Channel(i64),
    /// And for the channels in it that are in step with it.
    Category(i64),
}

impl Whose {
    fn path(self, guild: i64) -> String {
        match self {
            Self::Channel(id) => format!("guilds/{guild}/channels/{id}/overrides"),
            Self::Category(id) => format!("guilds/{guild}/categories/{id}/overrides"),
        }
    }
}

/// All those of a channel or a category.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(transparent)]
pub struct Overrides(Vec<Override>);

/// Somebody that's listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub target: Target,
    /// It's a role that's too high for them to change.
    pub is_locked: bool,
}

impl Overrides {
    pub fn of(&self, target: Target) -> Override {
        let own = self.0.iter().find(|one| one.target == target);
        own.cloned().unwrap_or(Override::none(target))
    }

    /// One that says nothing isn't there any more.
    pub fn put(&mut self, one: Override) {
        self.0.retain(|it| it.target != one.target);
        if one != Override::none(one.target) {
            self.0.push(one);
        }
    }

    /// For somebody to be listed before anything's said of them.
    pub fn list(&mut self, target: Target) {
        if self.0.iter().all(|it| it.target != target) {
            self.0.push(Override::none(target));
        }
    }

    /// Everybody, then the roles as the guild has them, then people. `rank`: of whoever's looking.
    pub fn lines(&self, roles: &[Role], rank: i64) -> Vec<Line> {
        let has = |role: &Role| self.0.iter().any(|it| it.target == Target::Role(role.id));
        let everyone = roles.iter().filter(|role| role.is_everyone);
        let others = roles.iter().filter(|role| !role.is_everyone && has(role));
        let line = |role: &Role| Line {
            target: Target::Role(role.id),
            is_locked: !role.is_everyone && role.position >= rank,
        };
        let people = self.0.iter().filter(|it| matches!(it.target, Target::Member(_)));
        let people = people.map(|it| Line { target: it.target, is_locked: false });
        everyone.chain(others).map(line).chain(people).collect()
    }

    pub fn are_as(&self, others: &Self) -> bool {
        are_same(&self.0, &others.0)
    }
}

pub async fn ask_overrides(
    server: &Server,
    guild: i64,
    whose: Whose,
) -> Result<Overrides, Failure> {
    server.get(whose.path(guild)).send().await
}

/// Gives how many channels were changed with their category.
pub async fn set_override(
    server: &Server,
    guild: i64,
    whose: Whose,
    one: &Override,
) -> Result<u64, Failure> {
    #[derive(Deserialize)]
    struct Set {
        #[serde(default)]
        synced_channels: u64,
    }
    let (kind, id) = match one.target {
        Target::Role(id) => ("role", id),
        Target::Member(id) => ("member", id),
    };
    let path = format!("{}/{kind}/{id}", whose.path(guild));
    let says = json!({ "allow": one.allow, "deny": one.deny });
    let set: Set = server.ask(Method::PUT, path).with(&says).send().await?;
    Ok(set.synced_channels)
}

/// The channel's become its category's.
pub async fn sync_channel(server: &Server, guild: i64, channel: i64) -> Result<(), Failure> {
    server.ask(Method::PUT, format!("guilds/{guild}/channels/{channel}/sync")).done().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::{Permissions, Says};

    fn role(id: i64, position: i64) -> Role {
        let said = json!({ "id": id, "name": "", "position": position, "is_everyone": id == 1 });
        Role::deserialize(&said).unwrap()
    }

    #[test]
    fn they_are_listed_in_order() {
        let roles = [role(4, 3), role(3, 2), role(2, 1), role(1, 0)];
        let mut all = Overrides::default();
        let hidden = |target| Override::none(target).saying(Permissions::VIEW_CHANNEL, Says::Deny);
        for target in [Target::Member(9), Target::Role(2), Target::Role(4)] {
            all.put(hidden(target));
        }
        let listed = |all: &Overrides| -> Vec<_> {
            all.lines(&roles, 3).iter().map(|it| (it.target, it.is_locked)).collect()
        };
        let [everyone, high, low, person] = [
            (Target::Role(1), false),
            (Target::Role(4), true),
            (Target::Role(2), false),
            (Target::Member(9), false),
        ];
        assert_eq!(listed(&all), [everyone, high, low, person]);
        // Somebody who's there without anything said doesn't count, and goes once it's taken back.
        let before = all.clone();
        all.list(Target::Member(8));
        all.list(Target::Member(9));
        assert_eq!(all.lines(&roles, 3).len(), 5);
        assert!(all.are_as(&before));
        all.put(all.of(Target::Role(2)).saying(Permissions::VIEW_CHANNEL, Says::Inherit));
        assert!(!listed(&all).contains(&low) && !all.are_as(&before));
    }
}
