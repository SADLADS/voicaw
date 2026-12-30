//! Keys as a browser tells a page of them, from GPUI's names.

pub struct Key {
    pub key: String,
    pub code: String,
    /// Windows' number for it, which pages still go by.
    pub number: u32,
    /// What it types.
    pub text: Option<String>,
}

pub fn key(name: &str, has_shift: bool) -> Option<Key> {
    let mut letters = name.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        let typed = if has_shift { letter.to_uppercase().collect() } else { letter.to_string() };
        let upper = letter.to_ascii_uppercase();
        let (code, number) = match upper {
            'A'..='Z' => (format!("Key{upper}"), upper.into()),
            '0'..='9' => (format!("Digit{upper}"), upper.into()),
            ',' | '<' => ("Comma".into(), 0xbc),
            '.' | '>' => ("Period".into(), 0xbe),
            '/' | '?' => ("Slash".into(), 0xbf),
            _ => (String::new(), 0),
        };
        return Some(Key { key: typed.clone(), code, number, text: Some(typed) });
    }
    let (key, number, text) = match name {
        "space" => (" ", 0x20, Some(" ")),
        "enter" => ("Enter", 0x0d, Some("\r")),
        "backspace" => ("Backspace", 0x08, None),
        "delete" => ("Delete", 0x2e, None),
        "home" => ("Home", 0x24, None),
        "end" => ("End", 0x23, None),
        "pageup" => ("PageUp", 0x21, None),
        "pagedown" => ("PageDown", 0x22, None),
        "left" => ("ArrowLeft", 0x25, None),
        "up" => ("ArrowUp", 0x26, None),
        "right" => ("ArrowRight", 0x27, None),
        "down" => ("ArrowDown", 0x28, None),
        _ => return None,
    };
    let code = if key == " " { "Space" } else { key };
    Some(Key { key: key.into(), code: code.into(), number, text: text.map(Into::into) })
}
