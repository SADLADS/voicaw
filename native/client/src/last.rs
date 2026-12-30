//! Where somebody last was, for the app to start there and for the bird to lead back to (`utils/lastChat.js`). It says who
//! they talk to, so it's sealed like the rest that's kept, and forgotten when they log out.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::account::Session;
use crate::device::{Device, Trouble};
use crate::pages::Route;
use crate::server::Place;

const PURPOSE: &str = "voicaw/device-last/v1";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
struct Places {
    /// The last chat, or the last guild: that one opens its own last channel.
    chat: Option<Route>,
    /// The last page of the direct messages, which Friends is as well.
    direct: Option<Route>,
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
        for place in [&mut self.chat, &mut self.direct] {
            if place.as_ref() == Some(route) {
                *place = None;
            }
        }
    }
}

pub struct Last {
    device: Arc<Device>,
    file: String,
    now: Mutex<Places>,
    /// What's on the disk. None once they've logged out: nothing's kept after that.
    kept: Mutex<Option<Places>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Last {
    /// Waits for the disk. What can't be read is as if they'd been nowhere.
    pub fn open(device: &Arc<Device>, place: &Place, session: &Session) -> Self {
        let file = device.file_of("last", place, session.account.id);
        let kept: Places = device.kept(&file, PURPOSE).ok().flatten().unwrap_or_default();
        let (now, kept) = (Mutex::new(kept.clone()), Mutex::new(Some(kept)));
        Self { device: device.clone(), file, now, kept }
    }

    pub fn chat(&self) -> Option<Route> {
        locked(&self.now).chat.clone()
    }

    pub fn direct(&self) -> Option<Route> {
        locked(&self.now).direct.clone()
    }

    /// They're there now. To be kept by [`Self::keep`].
    pub fn turn(&self, route: &Route) {
        locked(&self.now).turn(route);
    }

    /// It's gone.
    pub fn forget(&self, route: &Route) {
        locked(&self.now).forget(route);
    }

    /// Waits for the disk. Whichever of several is the last to come here, it's how it is by then that's kept.
    pub fn keep(&self) -> Result<(), Trouble> {
        let mut kept = locked(&self.kept);
        let now = locked(&self.now).clone();
        if kept.as_ref().is_some_and(|kept| *kept != now) {
            self.device.keep(&self.file, PURPOSE, &now)?;
            *kept = Some(now);
        }
        Ok(())
    }

    /// They've logged out. Waits for the disk.
    pub fn end(&self) -> Result<(), Trouble> {
        *locked(&self.kept) = None;
        self.device.forget(&self.file)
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
            assert_eq!(friends_after, Places { chat: there, direct: Some(Route::Friends) });
        }
        assert_eq!(after(&[Route::Settings]), Places::default());
    }

    #[test]
    fn a_guild_is_kept_without_its_channel_beside_the_last_direct_message() {
        let places = after(&[Route::Direct(2), Route::Guild { guild: 7, channel: Some(9) }]);
        let guild = Route::Guild { guild: 7, channel: None };
        assert_eq!(places, Places { chat: Some(guild), direct: Some(Route::Direct(2)) });
    }

    #[test]
    fn whats_gone_is_only_forgotten_where_it_was() {
        let mut places = after(&[Route::Bot(3), Route::Friends]);
        places.forget(&Route::Bot(4));
        assert_eq!(places.chat, Some(Route::Bot(3)));
        places.forget(&Route::Bot(3));
        assert_eq!(places, Places { chat: None, direct: Some(Route::Friends) });
    }
}
