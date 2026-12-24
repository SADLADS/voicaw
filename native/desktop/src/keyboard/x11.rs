//! Keys on X11: shortcuts are taken from everybody else, the held key is heard as it's pressed.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::protocol::xkb::{self, ConnectionExt as _, PerClientFlag};
use x11rb::protocol::xproto::{
    ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask as Mask, GrabMode, ModMask,
    Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

use super::super::{Command, Heard, Held, OnHeard, Wanted};
use crate::keys::{Button, Hold, Shortcut};

pub(super) struct Commands {
    commands: Sender<Command>,
    connection: Arc<RustConnection>,
    window: Window,
}

impl Commands {
    pub(super) fn send(&self, command: Command) {
        let _ = self.commands.send(command);
        self.wake();
    }

    /// The thread waits for what X11 says, so X11 says there's something.
    fn wake(&self) {
        let message = ClientMessageEvent::new(32, self.window, self.window, [0; 5]);
        // Fails only without X11, when the thread's gone too.
        let _ = self.connection.send_event(false, self.window, Mask::NO_EVENT, message);
        let _ = self.connection.flush();
    }
}

impl Drop for Commands {
    fn drop(&mut self) {
        // Nothing can be sent any more, which ends the thread.
        self.commands = channel().0;
        self.wake();
    }
}

struct Keys {
    connection: Arc<RustConnection>,
    root: Window,
    window: Window,
    commands: Receiver<Command>,
    on_heard: OnHeard,
    /// Those it has, each with whether it's down.
    shortcuts: Vec<(Wanted, bool)>,
    hold: Option<Hold>,
    held: Held,
}

pub(super) fn start(on_heard: OnHeard) -> Result<Commands, Box<dyn std::error::Error>> {
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    let window = connection.generate_id()?;
    let (class, copied) = (WindowClass::INPUT_ONLY, x11rb::COPY_FROM_PARENT);
    let how = CreateWindowAux::new();
    connection.create_window(0, window, root, 0, 0, 1, 1, 0, class, copied, &how)?.check()?;
    // Held, a key repeats: without this, by going up and down again each time.
    connection.xkb_use_extension(1, 0)?.reply()?;
    let (repeats, none) = (PerClientFlag::DETECTABLE_AUTO_REPEAT, xkb::BoolCtrl::default());
    connection
        .xkb_per_client_flags(xkb::ID::USE_CORE_KBD.into(), repeats, repeats, none, none, none)?
        .reply()?;
    let connection = Arc::new(connection);
    let (commands, received) = channel();
    let mut keys = Keys {
        connection: connection.clone(),
        root,
        window,
        commands: received,
        held: Held { down: false, on_heard: on_heard.clone() },
        on_heard,
        shortcuts: Vec::new(),
        hold: None,
    };
    thread::Builder::new().name("keyboard".into()).spawn(move || keys.run())?;
    Ok(Commands { commands, connection, window })
}

/// With Caps Lock and Num Lock on as well, which are nothing to do with it. Num Lock is Mod2 everywhere.
fn also() -> [ModMask; 4] {
    let (caps, num) = (ModMask::LOCK, ModMask::M2);
    [ModMask::default(), caps, num, caps | num]
}

fn modifiers(shortcut: &Shortcut) -> ModMask {
    let held = [
        (shortcut.control, ModMask::CONTROL),
        (shortcut.alt, ModMask::M1),
        (shortcut.shift, ModMask::SHIFT),
        (shortcut.meta, ModMask::M4),
    ];
    held.iter().filter(|(held, _)| *held).fold(ModMask::default(), |all, (_, one)| all | *one)
}

impl Keys {
    fn run(&mut self) {
        // Ends without X11, as the whole app does.
        while let Ok(event) = self.connection.wait_for_event() {
            match event {
                Event::ClientMessage(message) if message.window == self.window => {
                    use std::sync::mpsc::TryRecvError::{Disconnected, Empty};
                    loop {
                        match self.commands.try_recv() {
                            Ok(command) => self.obey(command),
                            Err(Empty) => break,
                            Err(Disconnected) => return self.held.set(false),
                        }
                    }
                }
                Event::KeyPress(event) => {
                    let used =
                        u16::from(ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT | ModMask::M4);
                    let with = u16::from(event.state) & used;
                    let pressed = self.shortcuts.iter_mut().find(|(wanted, _)| {
                        let shortcut = &wanted.shortcut;
                        shortcut.key.x11() == event.detail && u16::from(modifiers(shortcut)) == with
                    });
                    if let Some((wanted, down @ false)) = pressed {
                        *down = true;
                        (self.on_heard)(Heard::Shortcut(wanted.name.clone()));
                    }
                }
                Event::KeyRelease(event) => {
                    for (wanted, down) in &mut self.shortcuts {
                        *down &= wanted.shortcut.key.x11() != event.detail;
                    }
                }
                Event::XinputRawKeyPress(event) => self.heard(Some(event.detail), None, true),
                Event::XinputRawKeyRelease(event) => self.heard(Some(event.detail), None, false),
                Event::XinputRawButtonPress(event) => self.heard(None, Some(event.detail), true),
                Event::XinputRawButtonRelease(event) => self.heard(None, Some(event.detail), false),
                _ => {}
            }
        }
        self.held.set(false);
    }

    fn heard(&mut self, key: Option<u32>, button: Option<u32>, down: bool) {
        let is = match self.hold {
            Some(Hold::Key(wanted)) => key == Some(wanted.x11().into()),
            Some(Hold::Button(wanted)) => {
                button
                    == Some(match wanted {
                        Button::Middle => 2,
                        // 4 to 7 are the wheel.
                        Button::Back => 8,
                        Button::Forward => 9,
                    })
            }
            None => false,
        };
        if is {
            self.held.set(down);
        }
    }

    // Whoever asked may have stopped waiting for the answer.
    fn obey(&mut self, command: Command) {
        match command {
            Command::Shortcuts(wanted, answer) => {
                for (old, _) in std::mem::take(&mut self.shortcuts) {
                    self.give_back(&old.shortcut);
                }
                let mut missing = Vec::new();
                for wanted in wanted {
                    if self.take(&wanted.shortcut).is_err() {
                        missing.push(wanted.name);
                    } else if wanted.only_try {
                        self.give_back(&wanted.shortcut);
                    } else {
                        self.shortcuts.push((wanted, false));
                    }
                }
                let _ = answer.send(missing);
            }
            Command::Hold(hold, answer) => {
                if hold != self.hold {
                    self.held.set(false);
                }
                let listens = self.listen(hold).is_ok() || hold.is_none();
                self.hold = hold.filter(|_| listens);
                let _ = answer.send(listens);
            }
        }
    }

    fn take(&self, shortcut: &Shortcut) -> Result<(), ReplyError> {
        let (key, with) = (shortcut.key.x11(), modifiers(shortcut));
        for also in also() {
            let mode = GrabMode::ASYNC;
            let taken = self.connection.grab_key(true, self.root, with | also, key, mode, mode)?;
            if let Err(error) = taken.check() {
                self.give_back(shortcut);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Only ever this program's own.
    fn give_back(&self, shortcut: &Shortcut) {
        for also in also() {
            let with = modifiers(shortcut) | also;
            let _ = self.connection.ungrab_key(shortcut.key.x11(), self.root, with);
        }
        let _ = self.connection.flush();
    }

    /// To every key, or every button, while there's one to hold.
    fn listen(&self, hold: Option<Hold>) -> Result<(), ReplyError> {
        self.connection.xinput_xi_query_version(2, 2)?.reply()?;
        let events = match hold {
            None => XIEventMask::default(),
            Some(Hold::Key(_)) => XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE,
            Some(Hold::Button(_)) => {
                XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_BUTTON_RELEASE
            }
        };
        let mask = EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![events] };
        self.connection.xinput_xi_select_events(self.root, &[mask])?.check()?;
        Ok(())
    }
}
