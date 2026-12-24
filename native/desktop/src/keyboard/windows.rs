//! Keys on Windows: shortcuts are its own, the held key is heard with Raw Input, which only listens. (A keyboard
//! hook would have every key of every app wait for us.)

// Every call to Windows here: the window is the thread's own, and what they point at outlives the call.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::thread;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK_EX, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, MapVirtualKeyW, RegisterHotKey, UnregisterHotKey, VK_NUMPAD0,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RAWKEYBOARD, RID_INPUT,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, PostMessageW, PostQuitMessage, RI_KEY_BREAK, RI_KEY_E0,
    RI_KEY_E1, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, RI_MOUSE_BUTTON_5_DOWN,
    RI_MOUSE_BUTTON_5_UP, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_HOTKEY, WM_INPUT,
};
use windows::core::{Result, w};

use super::{Command, Heard, Held, OnHeard, Wanted};
use crate::keys::{Button, Hold, Key, Shortcut};
use crate::{App, Place, message_window};

/// There's a command.
const COMMAND: u32 = WM_APP;

pub(super) struct Commands {
    on_heard: OnHeard,
    /// Made when first needed. Without, tried again the next time.
    thread: Option<Thread>,
}

pub(super) fn commands(_: App, _: Place, on_heard: OnHeard) -> Commands {
    Commands { on_heard, thread: None }
}

impl Commands {
    pub(super) fn send(&mut self, command: Command) {
        let nothing = match &command {
            Command::Shortcuts(wanted, _) => wanted.is_empty(),
            Command::Hold(hold, _) => hold.is_none(),
        };
        if self.thread.is_none() && !nothing {
            self.thread = start(self.on_heard.clone()).ok();
        }
        if let Some(thread) = &self.thread {
            let _ = thread.commands.send(command);
            thread.wake(COMMAND);
        }
    }
}

struct Thread {
    commands: Sender<Command>,
    window: isize,
}

impl Thread {
    fn wake(&self, message: u32) {
        let window = HWND(self.window as *mut _);
        // Fails only when it's gone, which it isn't before this is.
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.wake(WM_CLOSE);
    }
}

struct Keys {
    window: HWND,
    commands: Receiver<Command>,
    on_heard: OnHeard,
    /// Each known to Windows by its place here. None for those it doesn't have.
    shortcuts: Vec<Option<Wanted>>,
    hold: Option<Hold>,
    held: Held,
}

thread_local! {
    static KEYS: RefCell<Option<Keys>> = const { RefCell::new(None) };
}

fn start(on_heard: OnHeard) -> io::Result<Thread> {
    let (commands, received) = channel();
    let (ready, window) = sync_channel(1);
    thread::Builder::new().name("keyboard".into()).spawn(move || {
        let window = message_window::open(w!("voicaw.keyboard"), "Voicaw", self::received);
        if let Ok(window) = &window {
            KEYS.set(Some(Keys {
                window: *window,
                commands: received,
                held: Held { down: false, on_heard: on_heard.clone() },
                on_heard,
                shortcuts: Vec::new(),
                hold: None,
            }));
        }
        let there = window.is_ok();
        let _ = ready.send(window.map(|window| window.0 as isize));
        if there {
            message_window::hear();
        }
    })?;
    let window = window.recv().map_err(io::Error::other)?.map_err(io::Error::other)?;
    Ok(Thread { commands, window })
}

/// Windows' name for the key, with the layout there is now.
fn virtual_key(key: Key) -> u32 {
    match key.numpad_digit() {
        // By its place it would be an arrow and the like, as without Num Lock.
        Some(digit) => (VK_NUMPAD0.0 + digit).into(),
        None => unsafe { MapVirtualKeyW(key.sent().into(), MAPVK_VSC_TO_VK_EX) },
    }
}

fn modifiers(shortcut: &Shortcut) -> HOT_KEY_MODIFIERS {
    let held = [
        (shortcut.control, MOD_CONTROL),
        (shortcut.alt, MOD_ALT),
        (shortcut.shift, MOD_SHIFT),
        (shortcut.meta, MOD_WIN),
    ];
    held.iter().filter(|(held, _)| *held).fold(MOD_NOREPEAT, |all, (_, one)| all | *one)
}

impl Keys {
    fn obey(&mut self) {
        // Whoever asked may have stopped waiting for the answer.
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Shortcuts(wanted, answer) => {
                    let _ = answer.send(self.set_shortcuts(wanted));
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
    }

    fn set_shortcuts(&mut self, wanted: Vec<Wanted>) -> Vec<String> {
        for (id, _) in self.shortcuts.iter().enumerate().filter(|(_, it)| it.is_some()) {
            self.give_back(id);
        }
        let mut missing = Vec::new();
        self.shortcuts = wanted
            .into_iter()
            .enumerate()
            .map(|(id, wanted)| {
                let (with, key) = (modifiers(&wanted.shortcut), virtual_key(wanted.shortcut.key));
                let window = Some(self.window);
                if unsafe { RegisterHotKey(window, id as i32, with, key) }.is_err() {
                    missing.push(wanted.name);
                    return None;
                }
                if wanted.only_try {
                    self.give_back(id);
                    return None;
                }
                Some(wanted)
            })
            .collect();
        missing
    }

    fn give_back(&self, id: usize) {
        let _ = unsafe { UnregisterHotKey(Some(self.window), id as i32) };
    }

    /// To every key, or the mouse, while there's one to hold.
    fn listen(&self, hold: Option<Hold>) -> Result<()> {
        // What they are to everything that has buttons: a "generic desktop" device's keyboard and mouse.
        let (generic, mouse, keyboard) = (1, 2, 6);
        let device = |kind, wanted: bool| RAWINPUTDEVICE {
            usUsagePage: generic,
            usUsage: kind,
            dwFlags: if wanted { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if wanted { self.window } else { HWND::default() },
        };
        let devices = [
            device(keyboard, matches!(hold, Some(Hold::Key(_)))),
            device(mouse, matches!(hold, Some(Hold::Button(_)))),
        ];
        for device in devices {
            let done =
                unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
            // One that wasn't listened to can't be stopped.
            if device.dwFlags != RIDEV_REMOVE {
                done?;
            }
        }
        Ok(())
    }

    fn input(&mut self, input: HRAWINPUT) {
        let mut data = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let header = size_of::<RAWINPUTHEADER>() as u32;
        let place = (&raw mut data).cast();
        let read = unsafe { GetRawInputData(input, RID_INPUT, Some(place), &mut size, header) };
        // Failed, which is -1, or more than fits.
        if read == u32::MAX || read < header {
            return;
        }
        let down = match self.hold {
            Some(Hold::Key(key)) if data.header.dwType == RIM_TYPEKEYBOARD.0 => {
                // SAFETY: that's what kind it is.
                change_of(key, &unsafe { data.data.keyboard })
            }
            Some(Hold::Button(button)) if data.header.dwType == RIM_TYPEMOUSE.0 => {
                // SAFETY: that's what kind it is, and any bits are a number.
                let buttons = unsafe { data.data.mouse.Anonymous.Anonymous.usButtonFlags };
                let (down, up) = match button {
                    Button::Middle => (RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP),
                    Button::Back => (RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP),
                    Button::Forward => (RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP),
                };
                let has = |one: u32| u32::from(buttons) & one != 0;
                has(down).then_some(true).or(has(up).then_some(false))
            }
            _ => None,
        };
        if let Some(down) = down {
            self.held.set(down);
        }
    }
}

/// Whether `key` went down or up, if it's that one.
fn change_of(key: Key, sent: &RAWKEYBOARD) -> Option<bool> {
    let flags = u32::from(sent.Flags);
    let number = match sent.MakeCode {
        // From a program, such as one for a mouse's extra buttons, that only says which key it means.
        0 => unsafe { MapVirtualKeyW(sent.VKey.into(), MAPVK_VK_TO_VSC_EX) as u16 },
        // Only Pause, which would be the left Ctrl.
        _ if flags & RI_KEY_E1 != 0 => return None,
        number if flags & RI_KEY_E0 != 0 => 0xe000 | number,
        number => number,
    };
    (number == key.sent()).then_some(flags & RI_KEY_BREAK == 0)
}

extern "system" fn received(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // None while it's being made.
    let with = |act: &mut dyn FnMut(&mut Keys)| {
        KEYS.with(|keys| {
            if let Ok(mut keys) = keys.try_borrow_mut()
                && let Some(keys) = keys.as_mut()
            {
                act(keys);
            }
        });
    };
    match message {
        COMMAND => with(&mut Keys::obey),
        WM_HOTKEY => with(&mut |keys| {
            if let Some(Some(wanted)) = keys.shortcuts.get(w.0) {
                (keys.on_heard)(Heard::Shortcut(wanted.name.clone()));
            }
        }),
        WM_INPUT => {
            with(&mut |keys| keys.input(HRAWINPUT(l.0 as *mut _)));
            // Windows clears up after it.
            return unsafe { DefWindowProcW(window, message, w, l) };
        }
        WM_CLOSE => {
            // The one way it's ended, by `Commands`. Its shortcuts go with it.
            let _ = unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => {
            with(&mut |keys| {
                let _ = keys.listen(None);
                keys.held.set(false);
            });
            drop(KEYS.take());
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures::executor::block_on;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSE_EVENT_FLAGS,
        MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, SendInput, VIRTUAL_KEY,
    };

    use super::*;
    use crate::keyboard::Keyboard;

    fn send(input: INPUT) {
        assert_eq!(unsafe { SendInput(&[input], size_of::<INPUT>() as i32) }, 1);
    }

    fn key(name: &str, down: bool) {
        let sent = Key::named(name).map_or(0, Key::sent);
        let far = if sent > 0xff { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        let up = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        let flags = KEYEVENTF_SCANCODE | far | up;
        let ki = KEYBDINPUT {
            wVk: VIRTUAL_KEY(0),
            wScan: sent & 0xff,
            dwFlags: flags,
            ..Default::default()
        };
        send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    }

    fn button(flags: MOUSE_EVENT_FLAGS) {
        let mi = MOUSEINPUT { mouseData: 1, dwFlags: flags, ..Default::default() };
        send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
    }

    /// Both in one: there's one keyboard for all tests.
    #[test]
    fn hears_shortcuts_and_a_key_thats_held() {
        let app = || App { id: "voicaw".into(), name: "Voicaw".into() };
        let (hear, heard) = channel();
        let mut keyboard =
            Keyboard::new(app(), Place::Desktop, move |heard| hear.send(heard).unwrap_or_default());
        let mut other = Keyboard::new(app(), Place::Desktop, |_| {});
        let wanted = |name: &str, shortcut: &str, only_try| Wanted {
            name: name.into(),
            about: String::new(),
            shortcut: shortcut.parse().unwrap_or_else(|_| panic!("{shortcut}")),
            only_try,
        };
        let mute = || wanted("mute", "Control+Shift+F9", false);
        let next = |what: &str| {
            heard.recv_timeout(Duration::from_secs(3)).unwrap_or_else(|_| panic!("{what}"))
        };
        let all = vec![mute(), wanted("free", "Control+Alt+num5", true)];
        assert!(block_on(keyboard.set_shortcuts(all)).is_empty());
        assert_eq!(block_on(other.set_shortcuts(vec![mute()])), ["mute"]);
        assert!(
            block_on(other.set_shortcuts(vec![wanted("free", "Control+Alt+num5", false)]))
                .is_empty()
        );
        for (name, down) in
            [("ControlLeft", true), ("ShiftLeft", true), ("F9", true), ("F9", false)]
        {
            key(name, down);
        }
        key("ShiftLeft", false);
        key("ControlLeft", false);
        assert_eq!(next("the shortcut"), Heard::Shortcut("mute".into()));

        assert!(block_on(keyboard.hold(Hold::named("ControlRight"))));
        key("ControlLeft", true);
        key("ControlLeft", false);
        for down in [true, true, false] {
            key("ControlRight", down);
        }
        assert_eq!(next("the key going down"), Heard::Held(true));
        assert_eq!(next("the key going up"), Heard::Held(false));
        assert!(block_on(keyboard.hold(Hold::named("Mouse4"))));
        button(MOUSEEVENTF_XDOWN);
        assert_eq!(next("the button going down"), Heard::Held(true));
        // No longer listened for: as if it went up.
        assert!(block_on(keyboard.hold(None)));
        assert_eq!(next("the end of it"), Heard::Held(false));
        button(MOUSEEVENTF_XUP);
        assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
    }
}
