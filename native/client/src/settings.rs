//! What's chosen on this device, whoever's logged in (today's app keeps it in `localStorage`). Never sent anywhere. In
//! a plain file, as the theme's needed for the first picture, before the keyring has given its key: nothing that's
//! anybody's secret goes in here.

use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::device::files;
use crate::theme::{Theme, ThemeChoice};

pub(crate) const FILE: &str = "settings.json";

/// Each with what it is when nobody's chosen.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "or_usual")]
    theme: ThemeChoice,
    #[serde(deserialize_with = "or_usual")]
    seasons_are_off: bool,
    #[serde(deserialize_with = "or_usual")]
    season: Option<Season>,
    #[serde(deserialize_with = "or_usual")]
    pub privacy: Privacy,
    /// Of a newer version of the app: they're left as they are.
    #[serde(flatten)]
    others: Map<String, Value>,
}

/// Settings -> Privacy. Each is as convenient as it can be until somebody chooses otherwise
/// (`client/src/utils/privacy.js` says what each gives away).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct Privacy {
    #[serde(deserialize_with = "or_on")]
    pub invites_in_encrypted: bool,
    #[serde(deserialize_with = "or_on")]
    pub typing: bool,
    #[serde(deserialize_with = "or_on")]
    pub youtube: bool,
    #[serde(deserialize_with = "or_on")]
    pub gifs: bool,
    /// Pictures of links load by themselves.
    #[serde(deserialize_with = "or_on")]
    pub link_pictures: bool,
    /// Links are shown with more than their address at all.
    #[serde(deserialize_with = "or_on")]
    pub link_previews: bool,
    #[serde(deserialize_with = "or_on")]
    pub search_copy: bool,
    #[serde(deserialize_with = "or_on")]
    pub offline_copy: bool,
    #[serde(deserialize_with = "or_usual")]
    pub safety_numbers: bool,
    #[serde(deserialize_with = "or_usual")]
    pub clean_links: bool,
}

impl Default for Privacy {
    fn default() -> Self {
        Self {
            invites_in_encrypted: true,
            typing: true,
            youtube: true,
            gifs: true,
            link_pictures: true,
            link_previews: true,
            search_copy: true,
            offline_copy: true,
            safety_numbers: false,
            clean_links: false,
        }
    }
}

/// One that can't be read is as if it weren't there: the rest stays.
fn or_usual<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    from: D,
) -> Result<T, D::Error> {
    Ok(T::deserialize(Value::deserialize(from)?).unwrap_or_default())
}

fn or_on<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(from)?.as_bool().unwrap_or(true))
}

/// A theme that came by itself, and what it took the place of.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
struct Season {
    theme: Theme,
    year: i32,
    before: ThemeChoice,
    /// Not once somebody's chosen one since.
    is_on: bool,
}

impl Settings {
    pub fn theme(&self) -> ThemeChoice {
        self.theme
    }

    /// It's kept, over a season's too.
    pub fn set_theme(&mut self, theme: ThemeChoice) {
        if let Some(season) = &mut self.season {
            season.is_on = false;
        }
        self.theme = theme;
    }

    pub fn has_seasons(&self) -> bool {
        !self.seasons_are_off
    }

    /// Turned off, the theme from before comes back; turned on, the season's comes at once.
    pub fn set_seasons(&mut self, is_on: bool, (year, month): (i32, u8)) {
        self.seasons_are_off = !is_on;
        if is_on {
            self.check_season((year, month));
        } else {
            self.end_season();
        }
    }

    fn end_season(&mut self) {
        if let Some(season) = self.season.take()
            && season.is_on
            && self.theme == ThemeChoice::Theme(season.theme)
        {
            self.theme = season.before;
        }
    }

    /// Puts on October's or December's theme, once each year, or the one from before when the month's over. For when the
    /// app starts, each hour, and when it's looked at again. `month`: from 1.
    pub fn check_season(&mut self, (year, month): (i32, u8)) {
        if self.seasons_are_off {
            return;
        }
        let theme = match month {
            10 => Some(Theme::Halloween),
            12 => Some(Theme::Christmas),
            _ => None,
        };
        if self.season.map(|season| (season.theme, season.year)) == theme.map(|theme| (theme, year))
        {
            return;
        }
        self.end_season();
        if let Some(theme) = theme {
            let (before, new) = (self.theme, ThemeChoice::Theme(theme));
            // If it's on already, somebody chose it: it stays.
            self.season = Some(Season { theme, year, before, is_on: before != new });
            self.theme = new;
        }
    }
}

/// Where they're kept.
pub struct Keeping {
    file: PathBuf,
    kept: Settings,
}

impl Keeping {
    /// `folder`: the app's own. What can't be read is as if nobody had chosen anything.
    pub fn open(folder: &Path) -> Self {
        let file = folder.join(FILE);
        let read = files::read(&file).ok().flatten();
        let kept = read.and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default();
        Self { file, kept }
    }

    pub fn get(&self) -> &Settings {
        &self.kept
    }

    /// Whether anything's different now. It is even if it can't be written down.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) -> io::Result<bool> {
        let before = self.kept.clone();
        change(&mut self.kept);
        if self.kept == before {
            return Ok(false);
        }
        if let Some(folder) = self.file.parent() {
            files::own_folder(folder)?;
        }
        files::write(&self.file, &serde_json::to_vec_pretty(&self.kept)?)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;

    fn read(json: Value) -> Settings {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn what_cant_be_read_doesnt_take_the_rest_with_it() {
        assert_eq!(read(json!({})), Settings::default());
        let settings = read(json!({
            "theme": "of the future", "privacy": { "gifs": false, "typing": 7, "clean_links": true }, "volume": 3,
        }));
        assert_eq!(settings.theme(), ThemeChoice::default());
        let privacy = Privacy { gifs: false, clean_links: true, ..Privacy::default() };
        assert_eq!(settings.privacy, privacy);
        assert_eq!(json!(settings)["volume"], 3);
        for theme in Theme::ALL.map(ThemeChoice::Theme).into_iter().chain([ThemeChoice::System]) {
            let mut settings = Settings::default();
            settings.set_theme(theme);
            assert_eq!(read(json!(settings)).theme(), theme);
        }
        let mut settings = Settings::default();
        settings.set_theme(ThemeChoice::System);
        assert_eq!(json!(settings)["theme"], "system");
    }

    #[test]
    fn they_are_kept() {
        let folder = std::env::temp_dir().join(format!("voicaw-settings-{}", std::process::id()));
        let mut keeping = Keeping::open(&folder);
        assert!(!keeping.change(|_| {}).unwrap() && !folder.exists());
        assert!(keeping.change(|settings| settings.privacy.typing = false).unwrap());
        assert!(!Keeping::open(&folder).get().privacy.typing);
        fs::write(folder.join("settings.json"), "{ broken").unwrap();
        assert_eq!(Keeping::open(&folder).get(), &Settings::default());
        fs::remove_dir_all(&folder).unwrap();
    }

    /// As `client/src/utils/theme.test.js`.
    #[test]
    fn seasons_come_and_go() {
        let theme = |settings: &Settings| settings.theme();
        let (halloween, christmas) = (Theme::Halloween.into(), Theme::Christmas.into());
        let light = ThemeChoice::Theme(Theme::Light);
        let mut settings = Settings::default();
        settings.set_theme(light);
        settings.check_season((2026, 9));
        assert_eq!(theme(&settings), light);
        settings.check_season((2026, 10));
        assert_eq!(theme(&settings), halloween);
        settings.check_season((2026, 11));
        assert_eq!(theme(&settings), light);
        settings.check_season((2026, 12));
        assert_eq!(theme(&settings), christmas);
        // Another one's chosen: it stays, that month and after it, until next year.
        settings.set_theme(ThemeChoice::System);
        settings.check_season((2026, 12));
        settings.check_season((2027, 1));
        assert_eq!(theme(&settings), ThemeChoice::System);
        settings.check_season((2027, 10));
        assert_eq!(theme(&settings), halloween);
        // Not looked at in November: straight on to the next one, and back to what was there before both.
        settings.check_season((2027, 12));
        assert_eq!(theme(&settings), christmas);
        settings.set_seasons(false, (2027, 12));
        assert_eq!(theme(&settings), ThemeChoice::System);
        settings.check_season((2027, 12));
        assert_eq!(theme(&settings), ThemeChoice::System);
        settings.set_seasons(true, (2027, 12));
        assert_eq!(theme(&settings), christmas);
        // Chosen before its month: it's nobody's to take away.
        let mut settings = Settings::default();
        settings.set_theme(christmas);
        settings.check_season((2026, 12));
        settings.check_season((2027, 1));
        assert_eq!(theme(&settings), christmas);
    }
}
