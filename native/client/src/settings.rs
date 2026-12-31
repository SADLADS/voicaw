//! What's chosen on this device, whoever's logged in (today's app keeps it in `localStorage`). Never sent anywhere. In
//! a plain file, as the theme's needed for the first picture, before the keyring has given its key: nothing that's
//! anybody's secret goes in here.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::chat::Display;
use crate::dates;
use crate::device::files;
use crate::i18n::Language;
use crate::muting::Muting;
use crate::server;
use crate::sounds;
use crate::spelling;
use crate::streaming;
use crate::theme::{Theme, ThemeChoice};
use crate::voice;
use crate::volumes::Volumes;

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
    /// None: the system's.
    #[serde(deserialize_with = "or_usual")]
    pub language: Option<Language>,
    /// How dates and times are written.
    #[serde(deserialize_with = "or_usual")]
    pub dates: dates::Choice,
    #[serde(deserialize_with = "or_usual")]
    pub messages: Display,
    #[serde(deserialize_with = "or_usual")]
    pub spelling: spelling::Choice,
    /// None until there's been one.
    #[serde(deserialize_with = "or_usual")]
    pub window: Option<Place>,
    /// Of the list beside the rail. None: as wide as it is until somebody drags its edge.
    #[serde(deserialize_with = "or_usual")]
    pub list_width: Option<f32>,
    /// The folders on the rail that show their guilds, by their ids, which are random.
    #[serde(deserialize_with = "or_usual")]
    pub open_folders: BTreeSet<i64>,
    /// The categories whose channels aren't listed, in any guild.
    #[serde(deserialize_with = "or_usual")]
    pub closed_categories: BTreeSet<i64>,
    /// Who's in a group isn't shown beside its chat.
    #[serde(deserialize_with = "or_usual")]
    pub hides_members: bool,
    /// Nor who's in a guild beside its channels.
    #[serde(deserialize_with = "or_usual")]
    pub hides_guild_members: bool,
    /// Voice channels open with what's written in them, as the last one was left.
    #[serde(deserialize_with = "or_usual")]
    pub shows_voice_chat: bool,
    /// Of every video in a message.
    #[serde(deserialize_with = "or_usual")]
    pub video_loudness: Loudness,
    /// Of what's watched together.
    #[serde(deserialize_with = "or_usual")]
    pub party_loudness: Loudness,
    #[serde(deserialize_with = "or_usual")]
    pub pip: PictureInPicture,
    /// Of every PDF.
    #[serde(deserialize_with = "or_usual")]
    pub pdf_zoom: PdfZoom,
    /// Of every book's text.
    #[serde(deserialize_with = "or_usual")]
    pub book_text: BookText,
    #[serde(deserialize_with = "or_usual")]
    pub muting: Muting,
    #[serde(deserialize_with = "or_usual")]
    pub voice: voice::Choice,
    /// Of each person's voice.
    #[serde(deserialize_with = "or_usual")]
    pub volumes: Volumes,
    /// And of each one's screen.
    #[serde(deserialize_with = "or_usual")]
    pub stream_volumes: Volumes,
    #[serde(deserialize_with = "or_usual")]
    pub view_quality: ViewQuality,
    /// Of our own screen, for others.
    #[serde(deserialize_with = "or_usual")]
    pub stream_quality: streaming::Quality,
    #[serde(deserialize_with = "or_usual")]
    pub sounds: sounds::Choice,
    /// Whose missing recovery code isn't to be spoken of any more here.
    #[serde(deserialize_with = "or_usual")]
    pub no_code_dismissed: Option<i64>,
    /// The addresses of the server chosen on the login screen. None: Voicaw's own.
    #[serde(deserialize_with = "or_usual")]
    server: Option<(String, String)>,
    /// Of a newer version of the app: they're left as they are.
    #[serde(flatten)]
    others: Map<String, Value>,
}

/// Where the window was. If it was as big as its screen, where it was before that.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub is_maximised: bool,
}

/// How loud something's played.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Loudness {
    /// From 0 to 1. It's kept while it's silent.
    volume: f32,
    pub is_muted: bool,
}

impl Default for Loudness {
    fn default() -> Self {
        Self::of(1.)
    }
}

impl Loudness {
    pub fn of(volume: f32) -> Self {
        Self { volume: volume.clamp(0., 1.), is_muted: volume <= 0. }
    }

    pub fn heard(self) -> f32 {
        if self.is_muted { 0. } else { self.volume.clamp(0., 1.) }
    }

    /// Silent, or as loud as it was before, which is never nothing.
    pub fn toggled(self) -> Self {
        let volume = if self.volume > 0. { self.volume } else { 1. };
        Self { volume, is_muted: !self.is_muted }
    }
}

/// Settings -> Appearance -> Picture in picture: what a video in a message does when it leaves the screen while it plays.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct PictureInPicture {
    /// It goes on in a corner when somebody goes to another chat or page.
    #[serde(deserialize_with = "or_on")]
    pub on_leave: bool,
    /// Also when it's scrolled out of sight. Only with the other one.
    #[serde(deserialize_with = "or_usual")]
    pub on_scroll: bool,
    /// Where it was last dragged to.
    #[serde(deserialize_with = "or_usual")]
    pub corner: Corner,
}

impl Default for PictureInPicture {
    fn default() -> Self {
        Self { on_leave: true, on_scroll: false, corner: Corner::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

impl Corner {
    pub fn of(is_left: bool, is_top: bool) -> Self {
        match (is_left, is_top) {
            (true, true) => Self::TopLeft,
            (false, true) => Self::TopRight,
            (true, false) => Self::BottomLeft,
            (false, false) => Self::BottomRight,
        }
    }
}

/// Which of the sizes others send their screens and cameras in comes to this device (`streamViewSettings.js`).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ViewQuality {
    /// As large as it's shown, while there's room for that.
    #[default]
    Auto,
    /// To save data.
    Low,
}

/// How large a PDF's pages are.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PdfZoom {
    /// As wide as fits, but no bigger than is good to read; a wide page all of it.
    #[default]
    Auto,
    Width,
    Page,
    /// 1 is a page's real size.
    Scale(f32),
}

impl PdfZoom {
    pub const SMALLEST: f32 = 0.25;
    pub const BIGGEST: f32 = 5.;

    /// As it's kept and shown: no closer than a hundredth.
    pub fn scale(scale: f32) -> Self {
        Self::Scale((scale.clamp(Self::SMALLEST, Self::BIGGEST) * 100.).round() / 100.)
    }
}

/// How large a book's text is, in hundredths.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct BookText(u16);

impl Default for BookText {
    fn default() -> Self {
        Self(100)
    }
}

impl BookText {
    const ALL: [u16; 8] = [80, 90, 100, 115, 130, 150, 175, 200];

    /// 1 is as large as the app's own.
    pub fn times(self) -> f32 {
        f32::from(self.0) / 100.
    }

    pub fn smaller(self) -> Option<Self> {
        Self::ALL.iter().rev().find(|size| **size < self.0).copied().map(Self)
    }

    pub fn bigger(self) -> Option<Self> {
        Self::ALL.iter().find(|size| **size > self.0).copied().map(Self)
    }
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
pub(crate) fn or_usual<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    from: D,
) -> Result<T, D::Error> {
    Ok(T::deserialize(Value::deserialize(from)?).unwrap_or_default())
}

pub(crate) fn or_on<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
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
    /// Which server somebody logs in to.
    pub fn server(&self) -> server::Place {
        let chosen = self.server.as_ref();
        chosen
            .and_then(|(api, socket)| server::Place::new(api, socket))
            .unwrap_or_else(server::Place::ours)
    }

    pub fn set_server(&mut self, place: &server::Place) {
        let addresses = || (place.api().to_string(), place.socket().to_string());
        self.server = (!place.is_ours()).then(addresses);
    }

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
    now: Settings,
    saving: Arc<Saving>,
}

/// What's still to be written down. It's the same one after each change, so that the last one's always what stays.
pub struct Saving {
    file: PathBuf,
    changed: Mutex<Option<Settings>>,
}

impl Keeping {
    /// `folder`: the app's own. What can't be read is as if nobody had chosen anything.
    pub fn open(folder: &Path) -> Self {
        let file = folder.join(FILE);
        let read = files::read(&file).ok().flatten();
        let now = read.and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default();
        Self { now, saving: Arc::new(Saving { file, changed: Mutex::default() }) }
    }

    /// Without anywhere to keep them.
    pub fn nowhere() -> Self {
        Self::open(Path::new(""))
    }

    pub fn get(&self) -> &Settings {
        &self.now
    }

    /// None if nothing's different. Otherwise it is from now on, and is to be saved, on another thread.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) -> Option<Arc<Saving>> {
        let before = self.now.clone();
        change(&mut self.now);
        (self.now != before).then(|| {
            *self.saving.waiting() = Some(self.now.clone());
            self.saving.clone()
        })
    }

    pub fn saving(&self) -> &Arc<Saving> {
        &self.saving
    }
}

impl Saving {
    fn waiting(&self) -> MutexGuard<'_, Option<Settings>> {
        self.changed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes down what's changed since the last time, if anything has. Waits for the disk.
    pub fn save(&self) -> io::Result<()> {
        // Written by one at a time, and what's changed meanwhile by the next.
        static WRITING: Mutex<()> = Mutex::new(());
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(changed) = self.waiting().take() else { return Ok(()) };
        let Some(folder) = self.file.parent().filter(|folder| !folder.as_os_str().is_empty())
        else {
            return Ok(());
        };
        files::own_folder(folder)?;
        files::write(&self.file, &serde_json::to_vec_pretty(&changed)?)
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
    fn it_is_as_loud_again_as_it_was() {
        let quiet = Loudness::of(0.4);
        assert_eq!((quiet.heard(), quiet.toggled().heard()), (0.4, 0.));
        assert_eq!(quiet.toggled().toggled(), quiet);
        let silent = Loudness::of(0.);
        assert!(silent.is_muted && silent.toggled().heard() == 1.);
        let read = |json: Value| read(json!({ "video_loudness": json })).video_loudness.heard();
        assert_eq!(read(json!({ "volume": 7, "is_muted": false })), 1.);
        assert_eq!(read(json!("loud")), 1.);
    }

    #[test]
    fn screens_come_as_they_are_unless_data_is_saved() {
        let read = |json: Value| read(json!({ "view_quality": json })).view_quality;
        assert_eq!(read(json!("low")), ViewQuality::Low);
        assert_eq!([read(json!("huge")), read(json!(null))], [ViewQuality::Auto; 2]);
    }

    #[test]
    fn a_video_goes_on_unless_somebody_said_otherwise() {
        let read = |json: Value| read(json!({ "pip": json })).pip;
        assert_eq!(read(json!(null)), PictureInPicture::default());
        let usual = PictureInPicture { corner: Corner::TopLeft, ..PictureInPicture::default() };
        assert_eq!(read(json!({ "corner": "top-left", "on_scroll": 3 })), usual);
        assert_eq!(read(json!({ "corner": "middle" })), PictureInPicture::default());
        assert!(!read(json!({ "on_leave": false })).on_leave);
    }

    #[test]
    fn they_are_kept() {
        let folder = std::env::temp_dir().join(format!("voicaw-settings-{}", std::process::id()));
        let mut keeping = Keeping::open(&folder);
        assert!(keeping.change(|_| {}).is_none());
        keeping.saving().save().unwrap();
        assert!(!folder.exists());
        let first = keeping.change(|settings| settings.privacy.typing = false).unwrap();
        let second = keeping.change(|settings| settings.language = Some(Language::Thai)).unwrap();
        // Whichever comes first writes both.
        second.save().unwrap();
        let kept = Keeping::open(&folder);
        assert!(!kept.get().privacy.typing && kept.get().language == Some(Language::Thai));
        fs::remove_file(folder.join(FILE)).unwrap();
        first.save().unwrap();
        assert!(!folder.join(FILE).exists());
        let mut nowhere = Keeping::nowhere();
        nowhere.change(|settings| settings.privacy.typing = false).unwrap().save().unwrap();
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
