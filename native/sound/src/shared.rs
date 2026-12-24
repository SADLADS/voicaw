//! What other programs play, to send with a shared screen or window.

use crate::Error;
use crate::devices::Stream;

/// Whose sound to share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// The program with this process id, and those it started.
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
    /// `on_heard` is given left and right, 48,000 a second, in pieces of any length, and silence while nothing's
    /// played. It's called on a thread that mustn't wait, and dropped if the sound stops by itself.
    pub fn hear(
        whose: Whose,
        on_heard: impl FnMut(&[[f32; 2]]) + Send + 'static,
    ) -> Result<Self, Error> {
        Ok(Self { _stream: crate::wasapi::hear_others(whose, Box::new(on_heard))? })
    }
}
