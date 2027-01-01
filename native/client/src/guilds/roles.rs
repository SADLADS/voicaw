//! Changing a guild's roles (`services/guildService.js`, `guild/RolesSettings.jsx`). Everybody in it is told.

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::permissions::{Permissions, Role};
use crate::server::{Failure, Server};

pub const LONGEST_ROLE_NAME: usize = 100;

/// What there is to change about one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleDraft {
    pub name: String,
    /// None: the usual one.
    pub color: Option<u32>,
    pub hoist: bool,
    pub mentionable: bool,
    pub permissions: Permissions,
}

impl RoleDraft {
    pub fn of(role: &Role) -> Self {
        Self {
            name: role.name.clone(),
            color: role.color,
            hoist: role.hoist,
            mentionable: role.mentionable,
            permissions: role.permissions,
        }
    }

    /// Everybody's has nothing but what it allows.
    fn said(&self, is_everyone: bool) -> Value {
        if is_everyone {
            return json!({ "permissions": self.permissions });
        }
        json!({
            "name": self.name,
            "color": self.color,
            "hoist": self.hoist,
            "mentionable": self.mentionable,
            "permissions": self.permissions,
        })
    }
}

#[derive(Deserialize)]
struct Made {
    id: i64,
}

/// Right above everybody's. Gives its id.
pub async fn create_role(server: &Server, guild: i64, name: &str) -> Result<i64, Failure> {
    let made: Made =
        server.post(format!("guilds/{guild}/roles"), &json!({ "name": name })).send().await?;
    Ok(made.id)
}

pub async fn change_role(
    server: &Server,
    guild: i64,
    role: &Role,
    to: &RoleDraft,
) -> Result<(), Failure> {
    let ask = server.ask(Method::PATCH, format!("guilds/{guild}/roles/{}", role.id));
    ask.with(&to.said(role.is_everyone)).done().await
}

pub async fn delete_role(server: &Server, guild: i64, role: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("guilds/{guild}/roles/{role}")).done().await
}

/// `order`: all but everybody's, the highest first.
pub async fn order_roles(server: &Server, guild: i64, order: &[i64]) -> Result<(), Failure> {
    let ask = server.ask(Method::PUT, format!("guilds/{guild}/roles/order"));
    ask.with(&json!({ "roleIds": order })).done().await
}

/// The order with one of them as the `to`th. None if it's there already.
pub fn with_role_at(order: &[i64], role: i64, to: usize) -> Option<Vec<i64>> {
    let mut all: Vec<i64> = order.iter().copied().filter(|id| *id != role).collect();
    all.insert(to.min(all.len()), role);
    (all != order).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_goes_where_it_is_put() {
        assert_eq!(with_role_at(&[1, 2, 3], 3, 0), Some(vec![3, 1, 2]));
        assert_eq!(with_role_at(&[1, 2, 3], 1, 1), Some(vec![2, 1, 3]));
        assert_eq!(with_role_at(&[1, 2, 3], 1, 9), Some(vec![2, 3, 1]));
        assert_eq!(with_role_at(&[1, 2, 3], 2, 1), None);
    }

    #[test]
    fn only_what_it_allows_is_said_of_everybodys() {
        let draft = RoleDraft {
            name: "Mods".into(),
            color: None,
            hoist: true,
            mentionable: false,
            permissions: Permissions::VIEW_CHANNEL,
        };
        assert_eq!(draft.said(true), json!({ "permissions": 1 }));
        let all = json!({ "name": "Mods", "color": null, "hoist": true, "mentionable": false, "permissions": 1 });
        assert_eq!(draft.said(false), all);
    }
}
