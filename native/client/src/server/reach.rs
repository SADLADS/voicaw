//! Whether the server can be reached right now, for the strip that says it can't (`client/src/utils/connection.js`).

use std::time::Instant;

/// How the connection of [`super::Live`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Socket {
    /// Nobody's logged in.
    #[default]
    Off,
    Connecting,
    /// It tries again then.
    Waiting {
        until: Instant,
    },
    Online,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    pub socket: Socket,
    /// Before it's been online the app's only starting: it isn't news then that it isn't.
    was_online: bool,
    /// The last request had no answer.
    is_silent: bool,
}

impl Reach {
    /// While this is so, errors needn't each say it.
    pub fn is_trouble(&self) -> bool {
        self.is_silent || (self.was_online && self.socket != Socket::Online)
    }

    /// Requests aren't answered, though the connection may be fine.
    pub fn is_silent(&self) -> bool {
        self.is_silent
    }

    /// Whether that's any different.
    pub(super) fn set_socket(&mut self, socket: Socket) -> bool {
        let before = *self;
        self.socket = socket;
        match socket {
            Socket::Online => (self.was_online, self.is_silent) = (true, false),
            Socket::Off => *self = Self::default(),
            Socket::Connecting | Socket::Waiting { .. } => {}
        }
        *self != before
    }

    pub(super) fn set_silent(&mut self, is_silent: bool) -> bool {
        std::mem::replace(&mut self.is_silent, is_silent) != is_silent
    }
}
