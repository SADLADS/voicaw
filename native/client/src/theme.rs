//! The themes: which one shows, and its colours and sizes, which come from the React app's
//! stylesheet at build time (Themes in docs/client.md).

use serde::{Deserialize, Serialize};

/// A colour as 0xRRGGBBAA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour(pub u32);

impl Colour {
    /// Red, green and blue, without anything behind it showing.
    pub fn solid(rgb: u32) -> Self {
        Self(rgb << 8 | 0xff)
    }
}

include!(concat!(env!("OUT_DIR"), "/colours.rs"));

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    Familiar,
    Halloween,
    Christmas,
    Slack,
}

/// What somebody chose in Settings: a theme, or the system's light or dark.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ThemeChoice {
    Theme(Theme),
    #[serde(with = "system")]
    System,
}

/// Written as "system", beside the themes' names.
mod system {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str("system")
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<(), D::Error> {
        let name = String::deserialize(from)?;
        if name == "system" { Ok(()) } else { Err(D::Error::custom("no such theme")) }
    }
}

impl From<Theme> for ThemeChoice {
    fn from(theme: Theme) -> Self {
        Self::Theme(theme)
    }
}

impl Default for ThemeChoice {
    fn default() -> Self {
        Self::Theme(Theme::Dark)
    }
}

impl ThemeChoice {
    /// What actually shows.
    pub fn resolve(self, system_is_light: bool) -> Theme {
        match self {
            Self::Theme(theme) => theme,
            Self::System if system_is_light => Theme::Light,
            Self::System => Theme::Dark,
        }
    }
}

impl Theme {
    pub const ALL: [Self; 6] =
        [Self::Dark, Self::Light, Self::Familiar, Self::Halloween, Self::Christmas, Self::Slack];

    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Familiar => "familiar",
            Self::Halloween => "halloween",
            Self::Christmas => "christmas",
            Self::Slack => "slack",
        }
    }

    pub fn colours(self) -> &'static Colours {
        match self {
            Self::Dark => &DARK,
            Self::Light => &LIGHT,
            Self::Familiar => &FAMILIAR,
            Self::Halloween => &HALLOWEEN,
            Self::Christmas => &CHRISTMAS,
            Self::Slack => &SLACK,
        }
    }

    /// The colours of the sidebar and the top bar: the theme's own, but Slack's are aubergine.
    pub fn side_colours(self) -> &'static Colours {
        match self {
            Self::Slack => &SLACK_SIDE,
            _ => self.colours(),
        }
    }

    /// Light underneath: for what only comes in light and dark, such as code highlighting.
    pub fn is_light(self) -> bool {
        matches!(self, Self::Light | Self::Slack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by vectors/themes.mjs: what Chrome works out from the same stylesheet.
    const VECTORS: &str = include_str!("../../vectors/data/themes.json");

    #[test]
    fn colours_are_what_chrome_shows() {
        let vectors: serde_json::Value = serde_json::from_str(VECTORS).unwrap();
        let expect = |name: &str, colours: &Colours| {
            let expected = vectors[name].as_object().unwrap();
            assert!(expected.len() > 40, "{name}");
            let ours = format!("{colours:?}");
            for (token, value) in expected {
                let value = value.as_u64().unwrap();
                let field = format!(" {token}: Colour({value})");
                assert!(ours.contains(&field), "{name} {token} isn't {value:08x}");
            }
            assert_eq!(ours.matches("Colour(").count(), expected.len(), "{name}");
        };
        for theme in Theme::ALL {
            expect(theme.name(), theme.colours());
        }
        expect("slack side", Theme::Slack.side_colours());
    }

    #[test]
    fn sizes_come_along() {
        assert_eq!((HEADER_HEIGHT, SIDEBAR_WIDTH, TEXT_BODY), (50., 260., 15.));
        assert_eq!(DURATION_FAST, 120.);
    }

    #[test]
    fn the_system_is_followed_only_when_chosen() {
        assert_eq!(ThemeChoice::System.resolve(true), Theme::Light);
        assert_eq!(ThemeChoice::System.resolve(false), Theme::Dark);
        assert_eq!(ThemeChoice::Theme(Theme::Slack).resolve(false), Theme::Slack);
        assert_eq!(ThemeChoice::default().resolve(true), Theme::Dark);
    }
}
