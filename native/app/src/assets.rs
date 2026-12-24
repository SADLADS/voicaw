//! What's built into the program to draw with: fonts and icons (made by native/assets/).

use std::{borrow::Cow, sync::OnceLock};

use anyhow::Result;
use gpui::{App, AssetSource, SharedString};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

pub const FONT: &str = "Figtree";
pub const EMOJI_FONT: &str = "Voicaw Twemoji";

/// The system's font for code: the ones today's app asks for by name, then what Linux systems
/// usually have.
pub fn code_font(cx: &App) -> SharedString {
    const WANTED: [&str; 8] = [
        "Menlo",
        "Consolas",
        "DejaVu Sans Mono",
        "Noto Sans Mono",
        "Adwaita Mono",
        "Ubuntu Mono",
        "Ubuntu Sans Mono",
        "Liberation Mono",
    ];
    static FOUND: OnceLock<SharedString> = OnceLock::new();
    let find = || {
        let there = cx.text_system().all_font_names();
        let found = WANTED.into_iter().find(|name| there.iter().any(|one| one == name));
        found.unwrap_or(FONT).into()
    };
    FOUND.get_or_init(find).clone()
}

macro_rules! fonts {
    ($($file:literal),* $(,)?) => {
        [$(Cow::Borrowed(include_bytes!(concat!("../../assets/fonts/", $file)).as_slice())),*]
    };
}

/// Every icon, by its constant in `icon`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let name = path.strip_prefix("icons/").and_then(|path| path.strip_suffix(".svg"));
        let found = name.and_then(|name| ICONS.binary_search_by_key(&name, |(n, _)| n).ok());
        Ok(found.map(|at| Cow::Borrowed(ICONS[at].1.as_bytes())))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(name, _)| format!("icons/{name}.svg").into()).collect())
    }
}

pub fn load_fonts(cx: &App) -> Result<()> {
    let fonts = fonts![
        "Figtree-Regular.ttf",
        "Figtree-Medium.ttf",
        "Figtree-SemiBold.ttf",
        "Figtree-Bold.ttf",
        "Figtree-ExtraBold.ttf",
        "Figtree-RegularItalic.ttf",
        "Figtree-SemiBoldItalic.ttf",
        "Figtree-BoldItalic.ttf",
        "Voicaw-Twemoji.ttf",
    ];
    cx.text_system().add_fonts(fonts.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_found_by_its_constant() {
        for path in Assets.list("").unwrap() {
            let svg = Assets.load(&path).unwrap().unwrap();
            assert!(svg.starts_with(b"<svg "), "{path}");
        }
        assert!(Assets.load(icon::TRASH).unwrap().is_some());
        assert!(Assets.load("icons/none.svg").unwrap().is_none());
    }
}
