//! Keys while another app is used: shortcuts, and one that's held to talk.
//!
//! Only the keys asked for are told. Holding one hears every key while it's asked for, as there's no other way
//! to hear one go up and leave it to the other app: only ask for it during a call.

use std::sync::Arc;

use futures::channel::oneshot;

use crate::keys::{Hold, Shortcut};
use crate::{App, Place};

#[cfg(target_os = "linux")]
#[path = "keyboard/linux.rs"]
mod heard;
#[cfg(windows)]
#[path = "keyboard/windows.rs"]
mod heard;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The shortcut with this name was pressed. Once, however long it's held.
    Shortcut(String),
    /// The key that's held to talk went down, or up.
    Held(bool),
}

/// A shortcut, and what it's for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub name: String,
    /// What it does, for the person, where the system asks them.
    pub about: String,
    pub shortcut: Shortcut,
    /// Only to see whether it could be had: other apps have it the rest of the time.
    pub only_try: bool,
}

enum Command {
    /// Answers with the names of those that can't be had, as another app has them.
    Shortcuts(Vec<Wanted>, oneshot::Sender<Vec<String>>),
    /// Answers whether it's listened for.
    Hold(Option<Hold>, oneshot::Sender<bool>),
}

type OnHeard = Arc<dyn Fn(Heard) + Send + Sync>;

pub struct Keyboard {
    commands: heard::Commands,
}

impl Keyboard {
    /// `heard` is called on another thread. Nothing's started before the first key's wanted.
    pub fn new(app: App, place: Place, heard: impl Fn(Heard) + Send + Sync + 'static) -> Self {
        Self { commands: heard::commands(app, place, Arc::new(heard)) }
    }

    /// In place of those before. Gives the names of those that can't be had, which on Wayland takes as long as
    /// the person does to choose.
    pub fn set_shortcuts(
        &mut self,
        wanted: Vec<Wanted>,
    ) -> impl Future<Output = Vec<String>> + use<> {
        let names: Vec<String> = wanted.iter().map(|wanted| wanted.name.clone()).collect();
        let (answer, answered) = oneshot::channel();
        self.commands.send(Command::Shortcuts(wanted, answer));
        // Nobody answers when there's nothing that hears keys.
        async { answered.await.unwrap_or(names) }
    }

    /// Listens for `key` going down and up, or no longer for any. Gives whether it can.
    pub fn hold(&mut self, key: Option<Hold>) -> impl Future<Output = bool> + use<> {
        let (answer, answered) = oneshot::channel();
        self.commands.send(Command::Hold(key, answer));
        async move { answered.await.unwrap_or(key.is_none()) }
    }
}

/// Whether the held key is down, told only when that changes: keys that are held repeat.
struct Held {
    down: bool,
    on_heard: OnHeard,
}

impl Held {
    fn set(&mut self, down: bool) {
        if self.down != down {
            self.down = down;
            (self.on_heard)(Heard::Held(down));
        }
    }
}
