//! Keys on Linux. On X11 any app can have them. On Wayland only the system does, and hands out shortcuts.
//!
//! What's held to talk always comes from X11, so on Wayland it's only heard in this app and in X11 ones (games,
//! mostly). The system could hand that out too, but then nothing else would get the key during a call.

use std::env;

use super::{Command, OnHeard};
use crate::{App, Place};

mod portal;
mod x11;

pub(super) struct Commands {
    app: App,
    place: Place,
    on_heard: OnHeard,
    /// Made when first needed. Without X11, tried again the next time.
    x11: Option<x11::Commands>,
    portal: Option<portal::Commands>,
}

pub(super) fn commands(app: App, place: Place, on_heard: OnHeard) -> Commands {
    Commands { app, place, on_heard, x11: None, portal: None }
}

impl Commands {
    pub(super) fn send(&mut self, command: Command) {
        let wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|it| !it.is_empty())
            || matches!(self.place, Place::Bus(_));
        let nothing = match &command {
            Command::Shortcuts(wanted, _) => wanted.is_empty(),
            Command::Hold(hold, _) => hold.is_none(),
        };
        if wayland && matches!(command, Command::Shortcuts(..)) {
            if self.portal.is_none() && !nothing {
                let (app, place) = (self.app.clone(), self.place.clone());
                self.portal = portal::start(app, place, self.on_heard.clone()).ok();
            }
            if let Some(portal) = &self.portal {
                // Fails only when the thread's gone, which it isn't before this is.
                let _ = portal.unbounded_send(command);
            }
            return;
        }
        if self.x11.is_none() && !nothing {
            self.x11 = x11::start(self.on_heard.clone()).ok();
        }
        if let Some(x11) = &self.x11 {
            x11.send(command);
        }
    }
}
