//! Where somebody last was, for the app to start there and for the bird to lead back to (`utils/lastChat.js`). It says who
//! they talk to, so it's sealed like the rest that's kept, and forgotten when they log out.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::account::Session;
use crate::device::{Device, Small, Trouble};
use crate::pages::Route;
use crate::server::Place;

const PURPOSE: &str = "voicaw/device-last/v1";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
struct Places {
    /// The last chat, or the last guild: that one opens its own last channel.
    chat: Option<Route>,
    /// The last page of the direct messages, which Friends is as well.
    direct: Option<Route>,
    /// The channel each guild opens at.
    channels: BTreeMap<i64, i64>,
}

impl Places {
    fn turn(&mut self, route: &Route) {
        let chat = match route {
            Route::Friends | Route::Settings => None,
            Route::Guild { guild, .. } => Some(Route::Guild { guild: *guild, channel: None }),
            chat => Some(chat.clone()),
        };
        self.chat = chat.or(self.chat.take());
        if route.is_direct() {
            self.direct = Some(route.clone());
        }
    }

    fn forget(&mut self, route: &Route) {
        if let Route::Guild { guild, .. } = route {
            self.channels.remove(guild);
        }
        for place in [&mut self.chat, &mut self.direct] {
            if place.as_ref() == Some(route) {
                *place = None;
            }
        }
    }
}

pub struct Last(Small<Places>);

impl Last {
    /// Waits for the disk. What can't be read is as if they'd been nowhere.
    pub fn open(device: &Arc<Device>, place: &Place, session: &Session) -> Self {
        Self(Small::open(device, ("last", PURPOSE), place, session))
    }

    pub fn chat(&self) -> Option<Route> {
        self.0.now().chat.clone()
    }

    pub fn direct(&self) -> Option<Route> {
        self.0.now().direct.clone()
    }

    /// They're there now. To be kept by [`Self::keep`].
    pub fn turn(&self, route: &Route) {
        self.0.now().turn(route);
    }

    pub fn channel(&self, guild: i64) -> Option<i64> {
        self.0.now().channels.get(&guild).copied()
    }

    /// The guild opens there again: only where there's something to read. To be kept as well.
    pub fn turn_channel(&self, guild: i64, channel: i64) {
        self.0.now().channels.insert(guild, channel);
    }

    /// It's gone.
    pub fn forget(&self, route: &Route) {
        self.0.now().forget(route);
    }

    /// Waits for the disk.
    pub fn keep(&self) -> Result<(), Trouble> {
        self.0.keep()
    }

    /// They've logged out. Waits for the disk.
    pub fn end(&self) -> Result<(), Trouble> {
        self.0.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(routes: &[Route]) -> Places {
        let mut places = Places::default();
        routes.iter().for_each(|route| places.turn(route));
        places
    }

    /// As `client/src/utils/lastChat.test.js`.
    #[test]
    fn a_chat_is_where_it_starts_and_other_pages_arent() {
        for chat in [Route::Notes, Route::Direct(2), Route::Group("g".into()), Route::Bot(3)] {
            let there = Some(chat.clone());
            let friends_after = after(&[chat.clone(), Route::Friends, Route::Settings]);
            assert_eq!((friends_after.chat, friends_after.direct), (there, Some(Route::Friends)));
        }
        assert_eq!(after(&[Route::Settings]), Places::default());
    }

    #[test]
    fn a_guild_is_kept_without_its_channel_beside_the_last_direct_message() {
        let places = after(&[Route::Direct(2), Route::Guild { guild: 7, channel: Some(9) }]);
        let guild = Route::Guild { guild: 7, channel: None };
        let direct = Some(Route::Direct(2));
        assert_eq!((places.chat, places.direct), (Some(guild), direct));
    }

    #[test]
    fn whats_gone_is_only_forgotten_where_it_was() {
        let mut places = after(&[Route::Bot(3), Route::Friends]);
        places.forget(&Route::Bot(4));
        assert_eq!(places.chat, Some(Route::Bot(3)));
        places.forget(&Route::Bot(3));
        assert_eq!((&places.chat, &places.direct), (&None, &Some(Route::Friends)));
        // And with a guild, where it was left. What an older version kept is read.
        places.channels = BTreeMap::from([(7, 9), (8, 10)]);
        places.forget(&Route::Guild { guild: 7, channel: None });
        assert_eq!(places.channels, BTreeMap::from([(8, 10)]));
        let old: Places = serde_json::from_str(r#"{"chat":"Notes","direct":null}"#).unwrap();
        assert_eq!(old, Places { chat: Some(Route::Notes), ..Places::default() });
    }
}
