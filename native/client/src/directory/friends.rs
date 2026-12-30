//! Who's a friend, who asked to be one, and the lists of them (`utils/friends.js`, `Friends.jsx`).

use serde::Deserialize;
use serde_json::Value;

use super::{Directory, Profile, Status, each};
use crate::suggestions::alphabetical;

/// Somebody who asked to be friends, or was asked, and when.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct Request {
    pub id: i64,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Friends {
    /// The newest first.
    pub friends: Vec<i64>,
    pub incoming: Vec<Request>,
    pub outgoing: Vec<Request>,
    /// They may see everybody there is.
    pub is_admin: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Friend,
    /// They asked us.
    Incoming,
    /// We asked them.
    Outgoing,
}

/// The lists of people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Among {
    /// Friends who are here.
    Online,
    /// Every friend.
    All,
    /// Whoever asked us, then whom we asked, each the newest first.
    Pending,
    /// Everybody with an account.
    Everyone,
}

impl Friends {
    pub(super) fn read(from: &Value) -> Self {
        #[derive(Deserialize)]
        struct Friend {
            id: i64,
        }
        let friends = each::<Friend>(&from["friends"]);
        Self {
            friends: friends.into_iter().map(|friend| friend.id).collect(),
            incoming: each(&from["incoming"]),
            outgoing: each(&from["outgoing"]),
            is_admin: from["admin"].as_bool().unwrap_or(false),
        }
    }

    pub fn relation(&self, person: i64) -> Option<Relation> {
        let has = |requests: &[Request]| requests.iter().any(|request| request.id == person);
        if self.friends.contains(&person) {
            Some(Relation::Friend)
        } else if has(&self.incoming) {
            Some(Relation::Incoming)
        } else {
            has(&self.outgoing).then_some(Relation::Outgoing)
        }
    }
}

impl Directory {
    /// By name, but for those who are pending.
    pub fn among(&self, which: Among) -> Vec<(i64, Option<Relation>)> {
        let friends = self.friends.friends.iter().copied();
        let friend = |id| (id, Some(Relation::Friend));
        let mut all: Vec<_> = match which {
            Among::Online => {
                friends.filter(|id| self.status(*id) != Status::Offline).map(friend).collect()
            }
            Among::All => friends.map(friend).collect(),
            Among::Pending => {
                let of = |requests: &[super::Request], how| {
                    requests.iter().map(|it| (it.id, Some(how))).collect::<Vec<_>>()
                };
                let mut all = of(&self.friends.incoming, Relation::Incoming);
                all.extend(of(&self.friends.outgoing, Relation::Outgoing));
                return all;
            }
            Among::Everyone => {
                let is_there =
                    |id: &i64| self.profile(*id).is_none_or(|it| it.deleted_at.is_none());
                let all = self.people.iter().map(|person| person.id).filter(is_there);
                all.map(|id| (id, self.friends.relation(id))).collect()
            }
        };
        all.sort_by_cached_key(|(id, _)| alphabetical(self.name(*id)));
        all
    }

    /// Whether they're called that, or it's in what they're called. `wanted`: in small letters.
    pub fn is_called(&self, person: i64, wanted: &str) -> bool {
        let is_in = |name: &str| name.to_lowercase().contains(wanted);
        self.profile(person).is_some_and(|it: &Profile| is_in(it.name()) || is_in(&it.username))
    }
}
