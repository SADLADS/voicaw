//! The keys shortcuts and push to talk can use: the key itself, wherever a keyboard layout puts its letter.

use std::fmt;
use std::str::FromStr;

/// By its number in Linux, which for most is also the one keyboards send Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(u8);

/// What a keyboard sends for the others comes after an 0xE0, or is just another number.
#[cfg(any(windows, test))]
const OTHERS: [(u8, u16); 28] = [
    (97, 0xe01d), // the right Ctrl
    (98, 0xe035),
    (99, 0xe037),
    (100, 0xe038),
    (102, 0xe047), // Home
    (103, 0xe048),
    (104, 0xe049),
    (105, 0xe04b),
    (106, 0xe04d),
    (107, 0xe04f),
    (108, 0xe050),
    (109, 0xe051),
    (110, 0xe052),
    (111, 0xe053),
    (125, 0xe05b), // the left Windows key
    (126, 0xe05c),
    (183, 0x64), // F13
    (184, 0x65),
    (185, 0x66),
    (186, 0x67),
    (187, 0x68),
    (188, 0x69),
    (189, 0x6a),
    (190, 0x6b),
    (191, 0x6c),
    (192, 0x6d),
    (193, 0x6e),
    (194, 0x76),
];

/// As the settings have them (KeyboardEvent.code).
const NAMES: &[(u8, &str)] = &[
    (1, "Escape"),
    (12, "Minus"),
    (13, "Equal"),
    (14, "Backspace"),
    (15, "Tab"),
    (26, "BracketLeft"),
    (27, "BracketRight"),
    (28, "Enter"),
    (29, "ControlLeft"),
    (39, "Semicolon"),
    (40, "Quote"),
    (41, "Backquote"),
    (42, "ShiftLeft"),
    (43, "Backslash"),
    (51, "Comma"),
    (52, "Period"),
    (53, "Slash"),
    (54, "ShiftRight"),
    (55, "NumpadMultiply"),
    (56, "AltLeft"),
    (57, "Space"),
    (58, "CapsLock"),
    (69, "NumLock"),
    (70, "ScrollLock"),
    (74, "NumpadSubtract"),
    (78, "NumpadAdd"),
    (83, "NumpadDecimal"),
    (97, "ControlRight"),
    (98, "NumpadDivide"),
    (99, "PrintScreen"),
    (100, "AltRight"),
    (102, "Home"),
    (103, "ArrowUp"),
    (104, "PageUp"),
    (105, "ArrowLeft"),
    (106, "ArrowRight"),
    (107, "End"),
    (108, "ArrowDown"),
    (109, "PageDown"),
    (110, "Insert"),
    (111, "Delete"),
    (125, "MetaLeft"),
    (126, "MetaRight"),
];

/// Letters and digits by where their row starts.
const ROWS: [(u8, &str); 4] =
    [(2, "1234567890"), (16, "QWERTYUIOP"), (30, "ASDFGHJKL"), (44, "ZXCVBNM")];
/// 0 to 9.
const NUMPAD: [u8; 10] = [82, 79, 80, 81, 75, 76, 77, 71, 72, 73];

impl Key {
    /// "KeyV", "Digit1", "F13", "Numpad4", "ControlLeft"...
    pub fn named(name: &str) -> Option<Self> {
        if let Some((key, _)) = NAMES.iter().find(|(_, its)| *its == name) {
            return Some(Self(*key));
        }
        let printed = |of: &str| {
            let mut rows = ROWS.iter();
            rows.find_map(|(from, row)| row.find(of).map(|at| from + at as u8)).map(Self)
        };
        let one =
            |text: &str, kind: fn(&u8) -> bool| text.len() == 1 && text.bytes().all(|it| kind(&it));
        if let Some(letter) = name.strip_prefix("Key") {
            return printed(letter).filter(|_| one(letter, u8::is_ascii_uppercase));
        }
        if let Some(digit) = name.strip_prefix("Digit") {
            return printed(digit).filter(|_| one(digit, u8::is_ascii_digit));
        }
        if let Some(digit) = name.strip_prefix("Numpad") {
            let at = usize::from(digit.bytes().next()?.checked_sub(b'0')?);
            return NUMPAD.get(at).filter(|_| digit.len() == 1).copied().map(Self);
        }
        match name.strip_prefix('F')?.parse().ok()? {
            number @ 1..=10 => Some(Self(58 + number)),
            number @ 11..=12 => Some(Self(76 + number)),
            number @ 13..=24 => Some(Self(170 + number)),
            _ => None,
        }
    }

    /// X11's number for it, with any keyboard since 2009, and on Wayland.
    #[cfg(target_os = "linux")]
    pub(crate) fn x11(self) -> u8 {
        self.0 + 8
    }

    /// X11's name for it on a US keyboard, which Wayland has too: "m", "Page_Up".
    #[cfg(target_os = "linux")]
    pub(crate) fn keysym(self) -> String {
        let of_row = |(from, row): &(u8, &str)| {
            let at = usize::from(self.0.checked_sub(*from)?);
            Some(row.get(at..=at)?.to_ascii_lowercase())
        };
        if let Some(printed) = ROWS.iter().find_map(of_row) {
            return printed;
        }
        if let Some(digit) = NUMPAD.iter().position(|key| *key == self.0) {
            return format!("KP_{digit}");
        }
        match self.0 {
            59..=68 => return format!("F{}", self.0 - 58),
            87..=88 => return format!("F{}", self.0 - 76),
            183..=194 => return format!("F{}", self.0 - 170),
            _ => {}
        }
        let name = NAMES.iter().find(|(key, _)| *key == self.0).map_or("", |(_, name)| name);
        match name {
            "Space" => "space",
            "Enter" => "Return",
            "Backspace" => "BackSpace",
            "PageUp" => "Page_Up",
            "PageDown" => "Page_Down",
            // The others a shortcut can have are named alike.
            name => name.strip_prefix("Arrow").unwrap_or(name),
        }
        .into()
    }

    /// What a keyboard sends for it, 0xE0 before it if there is one.
    #[cfg(any(windows, test))]
    pub(crate) fn sent(self) -> u16 {
        let other = OTHERS.iter().find(|(key, _)| *key == self.0);
        other.map_or(u16::from(self.0), |(_, sent)| *sent)
    }

    /// On the keypad, its digit.
    #[cfg(windows)]
    pub(crate) fn numpad_digit(self) -> Option<u16> {
        NUMPAD.iter().position(|key| *key == self.0).map(|digit| digit as u16)
    }
}

/// What's held to talk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Key(Key),
    Button(Button),
}

/// Of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Middle,
    Back,
    Forward,
}

impl Hold {
    /// As the settings have it: a key's name, or "Mouse3" (middle), "Mouse4" (back), "Mouse5" (forward).
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "Mouse3" => Self::Button(Button::Middle),
            "Mouse4" => Self::Button(Button::Back),
            "Mouse5" => Self::Button(Button::Forward),
            // They'd do what they do with every word said.
            "Escape" | "Backspace" | "Enter" | "Tab" => return None,
            name => Self::Key(Key::named(name)?),
        })
    }
}

/// Keys pressed together, as today's settings write them: "Control+Shift+M".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows key, Super.
    pub meta: bool,
    pub key: Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAShortcut;

impl fmt::Display for NotAShortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a shortcut")
    }
}

impl std::error::Error for NotAShortcut {}

impl FromStr for Shortcut {
    type Err = NotAShortcut;

    fn from_str(text: &str) -> Result<Self, NotAShortcut> {
        let (held, name) = text.rsplit_once('+').unwrap_or(("", text));
        let key = match name {
            "Up" | "Down" | "Left" | "Right" => Key::named(&format!("Arrow{name}")),
            name if name.len() == 1 => {
                Key::named(&format!("Key{name}")).or_else(|| Key::named(&format!("Digit{name}")))
            }
            name => match name.strip_prefix("num") {
                Some(digit) => Key::named(&format!("Numpad{digit}")),
                None => Key::named(name),
            },
        };
        let key = key.ok_or(NotAShortcut)?;
        let mut shortcut = Self { control: false, alt: false, shift: false, meta: false, key };
        for held in held.split('+').filter(|held| !held.is_empty()) {
            *match held {
                "Control" | "Ctrl" | "CommandOrControl" | "CmdOrCtrl" => &mut shortcut.control,
                "Alt" => &mut shortcut.alt,
                "Shift" => &mut shortcut.shift,
                "Super" | "Meta" => &mut shortcut.meta,
                _ => return Err(NotAShortcut),
            } = true;
        }
        Ok(shortcut)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use serde::Deserialize;

    use super::*;

    /// vectors/keys.mjs: what today's app has.
    #[derive(Deserialize)]
    struct Today {
        hold: HashMap<String, Option<u16>>,
        shortcuts: Vec<(String, String)>,
    }

    fn today() -> Today {
        serde_json::from_str(include_str!("../../vectors/data/keys.json")).expect("today's keys")
    }

    #[test]
    fn has_todays_keys_to_hold() {
        for (name, sent) in today().hold {
            match Hold::named(&name) {
                Some(Hold::Key(key)) => {
                    // The hook numbers F13 and on its own way.
                    if let Some(sent) = sent.filter(|_| key.0 < 183) {
                        assert_eq!(key.sent(), sent, "{name}");
                    }
                }
                Some(Hold::Button(_)) => assert_eq!(sent, None, "{name}"),
                None => panic!("{name}"),
            }
        }
        for name in [
            "Escape", "Enter", "KeyÄ", "Key1", "DigitA", "Numpad", "Numpad12", "F25", "F0", "", "F",
        ] {
            assert_eq!(Hold::named(name), None, "{name}");
        }
        assert_eq!((Key(183).sent(), Key::named("F13")), (0x64, Some(Key(183))));
    }

    #[test]
    fn reads_todays_shortcuts() {
        for (code, written) in today().shortcuts {
            let shortcut: Shortcut = written.parse().expect(&written);
            assert_eq!(Some(shortcut.key), Key::named(&code), "{written}");
            assert_eq!(shortcut.shift, written.contains("Shift+"), "{written}");
            assert_eq!(shortcut.control, written.contains("Control+"), "{written}");
        }
        let both: Result<Shortcut, _> = "CommandOrControl+Super+Alt+O".parse();
        assert!(both.is_ok_and(|it| it.control && it.meta && it.alt && !it.shift));
        for wrong in ["", "+", "Control+", "Control", "Hyper+A", "Control+KeyA+B", "Shift+Ä"] {
            assert!(wrong.parse::<Shortcut>().is_err(), "{wrong}");
        }
    }
}
