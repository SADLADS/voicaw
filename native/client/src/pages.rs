//! Which page is open and the ones before it, to go back to (today's app has the browser's addresses for it).

use serde::{Deserialize, Serialize};

/// Everything that can be open once somebody's logged in.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum Route {
    Friends,
    Notes,
    /// A person's id.
    Direct(i64),
    Group(String),
    /// A conversation's id, not the bot's.
    Bot(i64),
    /// Without a channel, the guild's own first one. `thread`: one of the channel's, open over it.
    Guild {
        guild: i64,
        channel: Option<i64>,
        #[serde(default)]
        thread: Option<i64>,
    },
    Settings,
}

impl Route {
    pub fn guild(guild: i64, channel: Option<i64>) -> Self {
        Self::Guild { guild, channel, thread: None }
    }

    /// The page at an address of today's app: `/dm/12`. None for one that isn't any of these, and for `/dm` itself, which
    /// is wherever somebody starts.
    pub fn read(address: &str) -> Option<Self> {
        let address = address.split('#').next()?;
        let (path, query) = address.split_once('?').unwrap_or((address, ""));
        let path = path.trim_matches('/');
        let parts: Vec<_> = path.split('/').collect();
        Some(match *parts {
            ["dm", "friends"] => Self::Friends,
            ["dm", "notes"] => Self::Notes,
            ["dm", "g", id] => Self::Group(id.to_owned()),
            ["dm", "b", id] => Self::Bot(id.parse().ok()?),
            ["dm", id] => Self::Direct(id.parse().ok()?),
            ["guild", guild] => Self::guild(guild.parse().ok()?, None),
            ["guild", guild, channel] => {
                let thread = query.split('&').find_map(|part| part.strip_prefix("thread="));
                Self::Guild {
                    guild: guild.parse().ok()?,
                    channel: Some(channel.parse().ok()?),
                    thread: thread.and_then(|thread| thread.parse().ok()),
                }
            }
            ["settings", ..] => Self::Settings,
            _ => return None,
        })
    }

    /// What [`Self::read`] reads.
    pub fn path(&self) -> String {
        match self {
            Self::Friends => "/dm/friends".to_owned(),
            Self::Notes => "/dm/notes".to_owned(),
            Self::Direct(id) => format!("/dm/{id}"),
            Self::Group(id) => format!("/dm/g/{id}"),
            Self::Bot(id) => format!("/dm/b/{id}"),
            Self::Guild { guild, channel: None, .. } => format!("/guild/{guild}"),
            Self::Guild { guild, channel: Some(channel), thread } => {
                let thread = thread.map(|thread| format!("?thread={thread}"));
                format!("/guild/{guild}/{channel}{}", thread.unwrap_or_default())
            }
            Self::Settings => "/settings".to_owned(),
        }
    }

    pub fn is_in_guild(&self) -> bool {
        matches!(self, Self::Guild { .. })
    }

    /// On the side of the direct messages, where the bird goes.
    pub fn is_direct(&self) -> bool {
        matches!(
            self,
            Self::Friends | Self::Notes | Self::Direct(_) | Self::Group(_) | Self::Bot(_)
        )
    }

    /// What's written there can't be read by the server. Friends counts as well, as nothing's written there.
    pub fn is_encrypted(&self) -> bool {
        self.is_direct() && !matches!(self, Self::Bot(_))
    }
}

/// As many as Chrome goes back.
const MOST: usize = 50;

pub struct History {
    /// Never empty.
    routes: Vec<Route>,
    at: usize,
}

impl History {
    pub fn new(first: Route) -> Self {
        Self { routes: vec![first], at: 0 }
    }

    pub fn now(&self) -> &Route {
        &self.routes[self.at]
    }

    /// Where forward went is forgotten. False when it's open already.
    pub fn go(&mut self, route: Route) -> bool {
        if *self.now() == route {
            return false;
        }
        self.routes.truncate(self.at + 1);
        self.routes.push(route);
        if self.routes.len() > MOST {
            self.routes.remove(0);
        }
        self.at = self.routes.len() - 1;
        true
    }

    /// For a page that's gone, or only leads to another: going back doesn't end up there again.
    pub fn replace(&mut self, route: Route) -> bool {
        if *self.now() == route {
            return false;
        }
        self.routes[self.at] = route;
        // Going back to the same page would look as if nothing happened.
        for beside in [self.at + 1, self.at] {
            if beside > 0 && self.routes.get(beside) == Some(&self.routes[beside - 1]) {
                self.routes.remove(beside);
                self.at -= usize::from(beside == self.at);
            }
        }
        true
    }

    pub fn can_go_back(&self) -> bool {
        self.at > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.at + 1 < self.routes.len()
    }

    pub fn back(&mut self) -> bool {
        let can = self.can_go_back();
        self.at -= usize::from(can);
        can
    }

    pub fn forward(&mut self) -> bool {
        let can = self.can_go_forward();
        self.at += usize::from(can);
        can
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUILD: Route = Route::Guild { guild: 7, channel: Some(99), thread: None };

    #[test]
    fn goes_back_and_forward() {
        let mut history = History::new(Route::Friends);
        assert!(!history.can_go_back() && !history.back() && !history.forward());
        assert!(history.go(Route::Direct(2)) && !history.go(Route::Direct(2)));
        assert!(history.go(GUILD));
        assert!(history.back() && history.back() && !history.back());
        assert_eq!(history.now(), &Route::Friends);
        assert!(history.forward());
        assert_eq!(history.now(), &Route::Direct(2));
        // Somewhere else from there: the guild's not ahead any more.
        assert!(history.go(Route::Settings) && !history.can_go_forward());
        assert!(history.back());
        assert_eq!(history.now(), &Route::Direct(2));
    }

    const THREAD: Route = Route::Guild { guild: 7, channel: Some(99), thread: Some(4) };

    #[test]
    fn reads_addresses_of_todays_app() {
        let guild = |channel| Some(Route::guild(7, channel));
        for (path, route) in [
            ("/dm/12", Some(Route::Direct(12))),
            ("/dm/notes/", Some(Route::Notes)),
            ("/dm/friends", Some(Route::Friends)),
            ("/dm/g/aB-3", Some(Route::Group("aB-3".into()))),
            ("/dm/b/4", Some(Route::Bot(4))),
            ("/guild/7", guild(None)),
            ("/guild/7/99?event=3", guild(Some(99))),
            ("/guild/7/99?full=1&thread=4#top", Some(THREAD)),
            ("/guild/7/99?thread=none", guild(Some(99))),
            ("/settings/privacy#keys", Some(Route::Settings)),
            ("/dm", None),
            ("/dm/ben", None),
            ("/invite/abc", None),
        ] {
            assert_eq!(Route::read(path), route, "{path}");
        }
        assert_eq!(Route::read(&THREAD.path()), Some(THREAD));
        assert_eq!(THREAD.path(), "/guild/7/99?thread=4");
    }

    #[test]
    fn a_page_thats_gone_isnt_gone_back_to() {
        let mut history = History::new(Route::Friends);
        for route in [GUILD, Route::Notes] {
            history.go(route);
        }
        history.back();
        assert!(history.replace(Route::Friends));
        // Neither the one before nor the one there is there twice.
        assert_eq!(history.now(), &Route::Friends);
        assert!(!history.can_go_back());
        assert!(history.forward());
        assert_eq!(history.now(), &Route::Notes);
        history.back();
        assert!(
            history.replace(Route::Notes) && !history.can_go_back() && !history.can_go_forward()
        );
    }

    #[test]
    fn only_so_many_are_remembered() {
        let mut history = History::new(Route::Friends);
        for person in 0..100 {
            history.go(Route::Direct(person));
        }
        let mut back = 0;
        while history.back() {
            back += 1;
        }
        assert_eq!((back, history.now()), (MOST - 1, &Route::Direct(50)));
    }

    #[test]
    fn the_server_cant_read_all_but_bots_and_guilds() {
        assert!(Route::Group("a".into()).is_encrypted() && Route::Friends.is_encrypted());
        assert!(Route::Bot(1).is_direct() && !Route::Bot(1).is_encrypted());
        assert!(!GUILD.is_direct() && !Route::Settings.is_encrypted());
    }
}
