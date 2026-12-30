//! The computer's microphone, speakers and camera, for a call.

use voicaw_camera::{Filming, Seen};
use voicaw_sound::{Error, Heard, Microphone, Settings, Speakers};

use crate::video;

/// Takes what the microphone hears.
pub type OnHeard = Box<dyn FnMut(Heard) + Send>;
/// Takes what the camera sees.
pub type OnSeen = Box<dyn FnMut(Seen<'_>) + Send>;
/// Fills what's played next, left and right. Dropped when the speakers stop.
pub type Fill = Box<dyn FnMut(&mut [[f32; 2]]) + Send>;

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
}
