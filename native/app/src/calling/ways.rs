//! The computer's microphone, speakers, camera and screen, for a call.

use futures::future::BoxFuture;
use tokio::task::spawn_blocking;
use voicaw_camera::{Filming, Seen};
use voicaw_sound::{Error, Heard, Microphone, Others, Settings, Speakers, Whose};

use super::games;
use crate::video;

/// Takes what the microphone hears.
pub type OnHeard = Box<dyn FnMut(Heard) + Send>;
/// Takes what the camera sees.
pub type OnSeen = Box<dyn FnMut(Seen<'_>) + Send>;
/// Fills what's played next, left and right. Dropped when the speakers stop.
pub type Fill = Box<dyn FnMut(&mut [[f32; 2]]) + Send>;

/// Takes pictures of a screen. Dropped when there are no more.
pub type OnPicture = Box<dyn FnMut(voicaw_screen::Picture<'_>) + Send>;

/// Told why a game's own pictures can't be had: its window is shared instead, or nothing any more.
pub type OnTrouble = Box<dyn FnMut(voicaw_screen::Unhooked) + Send>;

/// Takes what's heard with a screen, left and right. Dropped when there's no more.
pub type OnSound = Box<dyn FnMut(&[[f32; 2]]) + Send>;

/// What of the screen is shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    This(voicaw_screen::Id),
    /// What's drawn in that window by a game.
    Game(isize),
    /// Whatever the person says when the desktop asks them, as it does on Wayland.
    #[cfg(target_os = "linux")]
    Asked,
}

/// What it's shared with until that's dropped, or None if the person chose nothing.
pub type Sharing = Result<Option<Box<dyn Send>>, voicaw_screen::Error>;

/// A microphone, on until it's dropped.
pub trait Hears: Send {
    /// Other settings, without a gap.
    fn set(&self, settings: Settings);
}

/// How a call hears and is heard and seen: the computer's, or a test's own. All of it may wait for the system.
pub trait Ways: Send + Sync {
    fn microphone(
        &self,
        chosen: Option<&str>,
        settings: Settings,
        on_heard: OnHeard,
    ) -> Result<Box<dyn Hears>, Error>;

    /// They play until what's given is dropped.
    fn speakers(&self, chosen: Option<&str>, fill: Fill) -> Result<Box<dyn Send>, Error>;

    /// It's on, and has given its first picture, until what's given is dropped.
    fn camera(
        &self,
        chosen: Option<&str>,
        on_seen: OnSeen,
    ) -> Result<Box<dyn Send>, voicaw_camera::Error>;

    /// Whoever stops waiting for it has it end. On a Tokio runtime.
    fn screen(
        &self,
        source: Source,
        quality: voicaw_screen::Quality,
        on_picture: OnPicture,
        on_trouble: OnTrouble,
    ) -> BoxFuture<'static, Sharing>;

    /// What other programs play, until what's given is dropped.
    fn others(&self, whose: Whose, on_sound: OnSound) -> Result<Box<dyn Send>, Error>;
}

impl Hears for Microphone {
    fn set(&self, settings: Settings) {
        self.set(settings);
    }
}

impl Ways for video::Heard {
    fn microphone(
        &self,
        chosen: Option<&str>,
        settings: Settings,
        on_heard: OnHeard,
    ) -> Result<Box<dyn Hears>, Error> {
        let opened = Microphone::open(&self.sound, chosen, settings, &self.playing, on_heard)?;
        Ok(Box::new(opened))
    }

    fn speakers(&self, chosen: Option<&str>, mut fill: Fill) -> Result<Box<dyn Send>, Error> {
        let fill = move |samples: &mut [[f32; 2]], _| fill(samples);
        Ok(Box::new(Speakers::open(&self.sound, chosen, &self.playing, fill)?))
    }

    fn camera(
        &self,
        chosen: Option<&str>,
        on_seen: OnSeen,
    ) -> Result<Box<dyn Send>, voicaw_camera::Error> {
        #[cfg(feature = "drive")]
        if let Some(film) = std::env::var_os("VOICAW_DRIVE_CAMERA") {
            return super::pretend::film(film.into(), on_seen);
        }
        Ok(Box::new(Filming::start(chosen, on_seen)?))
    }

    fn screen(
        &self,
        source: Source,
        quality: voicaw_screen::Quality,
        on_picture: OnPicture,
        on_trouble: OnTrouble,
    ) -> BoxFuture<'static, Sharing> {
        Box::pin(async move {
            match source {
                Source::This(id) => {
                    let start = move || voicaw_screen::Sharing::start(id, quality, on_picture);
                    Ok(Some(Box::new(begun(start).await?) as Box<dyn Send>))
                }
                Source::Game(window) => {
                    let start = move || games::share(window, quality, on_picture, on_trouble);
                    Ok(Some(Box::new(begun(start).await?) as Box<dyn Send>))
                }
                #[cfg(target_os = "linux")]
                Source::Asked => asked::share(quality, on_picture).await,
            }
        })
    }

    fn others(&self, whose: Whose, on_sound: OnSound) -> Result<Box<dyn Send>, Error> {
        Ok(Box::new(Others::hear(whose, on_sound)?))
    }
}

/// Waits for the system, on another thread.
async fn begun(
    start: impl FnOnce() -> Result<voicaw_screen::Sharing, voicaw_screen::Error> + Send + 'static,
) -> Result<voicaw_screen::Sharing, voicaw_screen::Error> {
    spawn_blocking(start).await.unwrap_or(Err(voicaw_screen::Error::Gone))
}

#[cfg(target_os = "linux")]
mod asked {
    use std::sync::{Arc, Mutex, PoisonError};

    use tokio::task::AbortHandle;
    use voicaw_desktop::Place;
    use voicaw_desktop::screen::{Chosen, ask};
    use voicaw_screen::{Error, Quality};

    use super::{OnPicture, begun};
    use crate::shell;

    /// None once it's over.
    type Going = Arc<Mutex<Option<voicaw_screen::Sharing>>>;

    /// What the desktop may end too.
    struct Asked(Going, AbortHandle);

    fn end(going: &Going) {
        let sharing = going.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(sharing);
    }

    impl Drop for Asked {
        fn drop(&mut self) {
            end(&self.0);
            // With the desktop's session, which shows that something's shared.
            self.1.abort();
        }
    }

    pub async fn share(quality: Quality, on_picture: OnPicture) -> super::Sharing {
        let failed = |error: voicaw_desktop::screen::Error| Error::Other(error.to_string());
        let app = shell::app();
        let Some(chosen) = ask(&app, &Place::Desktop).await.map_err(failed)? else {
            return Ok(None);
        };
        let Chosen { pipewire, node, mut session } = chosen;
        let chosen = (pipewire, node);
        let start = move || voicaw_screen::Sharing::start_chosen(chosen, quality, on_picture);
        let going = Arc::new(Mutex::new(Some(begun(start).await?)));
        let theirs = going.clone();
        let waits = tokio::spawn(async move {
            session.ends().await;
            let _ = tokio::task::spawn_blocking(move || end(&theirs)).await;
        });
        Ok(Some(Box::new(Asked(going, waits.abort_handle()))))
    }
}
