//! Games that are being played, to be shared as they draw themselves: their windows stand still when a game has the whole screen
//! (`electron/gameCapture.js`). On Windows only.

use std::time::{Duration, Instant};

use voicaw_desktop::games::Steam;
use voicaw_screen::{Error, Quality, Sharing};

use super::ways::{OnPicture, OnTrouble};

/// How often they're looked for.
const AGAIN: Duration = Duration::from_secs(15);

/// Those that are being played.
#[derive(Default)]
pub struct Games {
    steam: Option<Steam>,
    processes: Vec<u32>,
    looked: Option<Instant>,
}

impl Games {
    /// Whether that's a game's process. Waits for the system.
    pub fn has(&mut self, process: u32) -> bool {
        if self.looked.is_none_or(|at| at.elapsed() > AGAIN) {
            self.looked = Some(Instant::now());
            self.processes = match can_be_shared() {
                true => {
                    let played = self.steam.get_or_insert_with(Steam::here).played();
                    played.into_iter().flat_map(|game| game.processes).collect()
                }
                false => Vec::new(),
            };
        }
        self.processes.contains(&process)
    }
}

/// What it takes, beside the program.
#[cfg(windows)]
fn files() -> Option<std::path::PathBuf> {
    let files = std::env::current_exe().ok()?.with_file_name("game-capture");
    voicaw_screen::can_look_into_games(&files).then_some(files)
}

#[cfg(windows)]
fn can_be_shared() -> bool {
    files().is_some()
}

#[cfg(target_os = "linux")]
fn can_be_shared() -> bool {
    cfg!(feature = "drive") && std::env::var_os("VOICAW_DRIVE_GAMES").is_some()
}

/// Its window until there's the game itself.
#[cfg(windows)]
pub fn share(
    window: isize,
    quality: Quality,
    on_picture: OnPicture,
    on_trouble: OnTrouble,
) -> Result<Sharing, Error> {
    match files() {
        Some(files) => Sharing::start_game(window, files, quality, on_picture, on_trouble),
        None => Sharing::start(voicaw_screen::Id::Window(window), quality, on_picture),
    }
}

/// Only its window: nothing looks into games here.
#[cfg(target_os = "linux")]
pub fn share(
    window: isize,
    quality: Quality,
    on_picture: OnPicture,
    mut on_trouble: OnTrouble,
) -> Result<Sharing, Error> {
    let sharing = Sharing::start(voicaw_screen::Id::Window(window), quality, on_picture)?;
    on_trouble(voicaw_screen::Unhooked::Failed);
    Ok(sharing)
}
