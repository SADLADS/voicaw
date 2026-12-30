//! What other programs play, to send with a shared screen or window.

use crate::Error;
use crate::devices::Stream;

/// Whose sound to share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// The program with this process id, and those it started.
    #[cfg(windows)]
    Program(u32),
    /// Every program's but this one's and those it started: a call's voices mustn't go back into it.
    AllButOurs,
}

pub(crate) type HearOthers = Box<dyn FnMut(&[[f32; 2]]) + Send>;

/// Heard until this is dropped.
pub struct Others {
    _stream: Stream,
}

impl Others {
    /// Whether this computer can. Waits for the system.
    pub fn can_be_heard() -> bool {
        #[cfg(target_os = "linux")]
        return crate::pulse::Pulse::connect().is_some();
        #[cfg(windows)]
        crate::wasapi::can_hear_others()
    }

    /// `on_heard` is given left and right, 48,000 a second, in pieces of any length, and silence while nothing's
    /// played. It's called on a thread that mustn't wait, and dropped if the sound stops by itself.
    pub fn hear(
        whose: Whose,
        on_heard: impl FnMut(&[[f32; 2]]) + Send + 'static,
    ) -> Result<Self, Error> {
        let on_heard = Box::new(on_heard);
        #[cfg(target_os = "linux")]
        let Whose::AllButOurs = whose;
        #[cfg(target_os = "linux")]
        let stream = crate::pulse::hear_others(on_heard)?;
        #[cfg(windows)]
        let stream = crate::wasapi::hear_others(whose, on_heard)?;
        Ok(Self { _stream: stream })
    }
}
