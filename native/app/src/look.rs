//! What the whole window looks like: the theme and its colours, and the language of its text. Both come from
//! Settings, and from the system where that's what's chosen.

use std::time::Duration;

use gpui::{App, Global, SharedString, Task, WindowAppearance, prelude::*};
use jiff::Zoned;
use voicaw_client::dates::Dates;
use voicaw_client::i18n::{Language, Values};
use voicaw_client::settings::{Keeping, Settings};
use voicaw_client::theme::{Colours, Theme};
use voicaw_desktop::{Place, motion};

use crate::calling::Calling;
use crate::spelling::Spelling;

/// How often it's looked whether October or December has begun, or is over.
const SEASONS: Duration = Duration::from_secs(60 * 60);

struct Look {
    kept: Keeping,
    theme: Theme,
    language: Language,
    dates: Dates,
}

impl Global for Look {}

impl Look {
    fn update(&mut self, cx: &App) {
        let settings = self.kept.get();
        self.theme = settings.theme().resolve(is_light(cx.window_appearance()));
        let system: Vec<_> = sys_locale::get_locales().collect();
        let system = || system.iter().map(String::as_str);
        self.language = settings.language.unwrap_or_else(|| Language::from_system(system()));
        self.dates = Dates::new(system(), settings.dates, self.language);
    }
}

fn is_light(system: WindowAppearance) -> bool {
    matches!(system, WindowAppearance::Light | WindowAppearance::VibrantLight)
}

fn month() -> (i32, u8) {
    let today = Zoned::now();
    (today.year().into(), today.month().unsigned_abs())
}

/// Before the first window.
pub fn start(kept: Keeping, cx: &mut App) {
    let (theme, language) = (Theme::default(), Language::default());
    let dates = Dates::new([], kept.get().dates, language);
    let mut look = Look { kept, theme, language, dates };
    look.update(cx);
    cx.set_global(look);
    check_season(cx);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(SEASONS).await;
            cx.update(check_season);
        }
    })
    .detach();
}

/// For a program that only shows a part of the app: that theme, and nothing's kept.
pub fn start_with(theme: Theme, cx: &mut App) {
    let mut settings = Keeping::nowhere();
    settings.change(|settings| {
        settings.set_seasons(false, month());
        settings.set_theme(theme.into());
    });
    start(settings, cx);
}

/// Before the app's gone.
pub fn save(cx: &App) -> Task<()> {
    let saving = cx.global::<Look>().kept.saving().clone();
    cx.background_spawn(async move { drop(saving.save()) })
}

/// Also when the window comes forward, as a computer may have slept through the month's first hour.
pub fn check_season(cx: &mut App) {
    cx.change_settings(|settings| settings.check_season(month()));
}

/// Whether things may move, which the system's settings say: asked again each time the window comes forward.
pub fn check_motion(cx: &App) {
    cx.spawn(async move |cx| {
        let less = cx.background_spawn(async { motion::wants_less(&Place::Desktop).await }).await;
        // It draws everything again only if that's new.
        cx.update(|cx| cx.set_reduce_motion(less));
    })
    .detach();
}

/// The system may have gone dark or light.
pub fn follow_system(cx: &mut App) {
    let before = cx.theme();
    cx.update_global::<Look, _>(|look, cx| look.update(cx));
    if cx.theme() != before {
        cx.refresh_windows();
    }
}

/// On anything that has an [`App`]: `cx.colours()`, `cx.t("common.close")`.
pub trait Looks {
    fn theme(&self) -> Theme;
    fn language(&self) -> Language;
    /// Every date and time that's shown is written by it.
    fn dates(&self) -> Dates;
    fn settings(&self) -> &Settings;
    /// All of the window is drawn again if anything's different, and it's kept.
    fn change_settings(&mut self, change: impl FnOnce(&mut Settings));

    fn colours(&self) -> &'static Colours {
        self.theme().colours()
    }

    /// Of the left side and the top.
    fn side_colours(&self) -> &'static Colours {
        self.theme().side_colours()
    }

    /// The app's text by its key (`client/src/i18n/`). Every key in the code is checked by a test, so it's written out:
    /// never put together.
    fn t(&self, key: &'static str) -> SharedString {
        SharedString::new_static(self.language().plain(key).unwrap_or(key))
    }

    /// One with `{{names}}` to fill in.
    fn t_with(&self, key: &'static str, values: &Values) -> SharedString {
        self.language().text(key, values).into()
    }

    /// One with a form for each `count`.
    fn t_count(&self, key: &'static str, count: u64, values: &Values) -> SharedString {
        self.language().plural_text(key, count, values).into()
    }
}

impl Looks for App {
    fn theme(&self) -> Theme {
        self.global::<Look>().theme
    }

    fn language(&self) -> Language {
        self.global::<Look>().language
    }

    fn dates(&self) -> Dates {
        self.global::<Look>().dates
    }

    fn settings(&self) -> &Settings {
        self.global::<Look>().kept.get()
    }

    fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let saving = self.update_global::<Look, _>(|look, cx| {
            let saving = look.kept.change(change)?;
            look.update(cx);
            Some(saving)
        });
        if let Some(saving) = saving {
            // Without room on the disk it's as chosen until the app's closed.
            self.background_spawn(async move { drop(saving.save()) }).detach();
            Spelling::follow_settings(self);
            Calling::follow_settings(self);
            self.refresh_windows();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    /// The keys a file asks for, in `.t("...")` and the others.
    fn keys(source: &str) -> impl Iterator<Item = (&str, bool)> {
        [(".t(", false), (".t_with(", false), (".t_count(", true)].into_iter().flat_map(
            |(call, is_counted)| {
                source.split(call).skip(1).filter_map(move |rest| {
                    Some((rest.trim_start().strip_prefix('"')?.split('"').next()?, is_counted))
                })
            },
        )
    }

    #[test]
    fn every_text_that_is_asked_for_is_there() {
        let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut found = 0;
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                // Not these tests. Git may have given it Windows' line ends.
                let source = fs::read_to_string(&path).unwrap();
                let source = source.split("#[cfg(test)]").next().unwrap();
                for (key, is_counted) in keys(source) {
                    let there = match is_counted {
                        true => Language::English.plain(&format!("{key}_other")),
                        false => Language::English.plain(key),
                    };
                    assert!(there.is_some(), "{}: there's no {key}", path.display());
                    found += 1;
                }
            }
        }
        assert!(found > 3, "{found}");
    }
}
