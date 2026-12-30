//! What somebody looks at in a call, on this device: whose screen they watch, and whose camera they've made large
//! (`stage.js`, and `watchStream` and `focusCamera` in `voiceClient.js`).

use voicaw_call::{Camera, What};

use super::room::Now;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looking {
    watching: Option<String>,
    /// A screen that's watched goes on meanwhile, small.
    focused: Option<String>,
}

impl Looking {
    pub fn watching(&self) -> Option<&str> {
        self.watching.as_deref()
    }

    pub fn focused(&self) -> Option<&str> {
        self.focused.as_deref()
    }

    /// What's shown large, and whose.
    pub fn stage(&self) -> Option<(What, &str)> {
        let camera = self.focused().map(|who| (What::Camera, who));
        camera.or_else(|| self.watching().map(|who| (What::Screen, who)))
    }

    /// Somebody's screen, over whichever camera is large; or none any more.
    pub(super) fn watch(&mut self, who: Option<&str>) {
        if who.is_some() {
            self.focused = None;
        }
        self.watching = who.map(str::to_owned);
    }

    /// Somebody's camera, or everybody again.
    pub(super) fn focus(&mut self, who: Option<&str>) {
        self.focused = who.map(str::to_owned);
    }

    /// Nobody looks at what there isn't any more. A camera that's only paused comes back.
    pub(super) fn follow(&mut self, now: Option<&Now>) {
        let there = |who: &String| now?.others.iter().find(|one| one.id == *who);
        self.watching.take_if(|who| !there(who).is_some_and(|one| one.shares_screen));
        self.focused.take_if(|who| now.is_none_or(|now| now.camera_of(who) == Camera::Off));
    }
}
