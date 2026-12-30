//! The cameras of this computer, and the pictures of one, as `client/src/voice/videoSettings.js` asks a browser for
//! them.

mod choose;
#[cfg(target_os = "linux")]
mod colours;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel, sync_channel};
use std::thread;
use std::time::Duration;

#[cfg(windows)]
pub use system::film_file;

/// How long the first picture may take: some need a while to wake.
const WAKING: Duration = Duration::from_secs(10);
/// How long the end may take.
const ENDING: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Camera {
    /// The system's, and the same after it's been unplugged.
    pub id: String,
    pub name: String,
}

/// NV12: brightness for each pixel, then colour for each four, as blue and red by turns. BT.601, 16 to 235.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    /// Both are even.
    pub size: (u32, u32),
    pub brightness: &'a [u8],
    pub colour: &'a [u8],
    /// Bytes from one row to the next, in both.
    pub row: usize,
}

pub enum Seen<'a> {
    Picture(Picture<'a>),
    /// It's gone, and nothing more comes.
    Lost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The system doesn't let us.
    NotAllowed,
    NoCamera,
    /// Another program has it.
    Busy,
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAllowed => f.write_str("the system doesn't allow it"),
            Self::NoCamera => f.write_str("there's no camera"),
            Self::Busy => f.write_str("another program has the camera"),
            Self::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

/// Those that give pictures we can use. May wait for the system.
pub fn cameras() -> Vec<Camera> {
    system::cameras()
}

/// A camera that's on until this is dropped.
pub struct Filming {
    stop: Arc<AtomicBool>,
    /// Ends when the thread has.
    over: Receiver<()>,
}

/// Where pictures come from. It's opened and used on one thread.
trait Source {
    /// Waits for the next, but not for long: false if there's none yet.
    fn next(&mut self, on_picture: &mut dyn FnMut(Picture<'_>)) -> Result<bool, Error>;
}

impl Filming {
    /// The chosen one, or another if it isn't there. It's on when this returns: the first picture has come.
    /// `on_seen` is called on a thread of its own; pictures it's too slow for are left out.
    pub fn start(
        chosen: Option<&str>,
        on_seen: impl FnMut(Seen<'_>) + Send + 'static,
    ) -> Result<Self, Error> {
        let chosen = chosen.map(str::to_owned);
        Self::with(move || system::open(chosen.as_deref()), on_seen)
    }

    fn with<S: Source>(
        open: impl FnOnce() -> Result<S, Error> + Send + 'static,
        mut on_seen: impl FnMut(Seen<'_>) + Send + 'static,
    ) -> Result<Self, Error> {
        let stop = Arc::new(AtomicBool::new(false));
        let (started, wait) = sync_channel(1);
        let (ending, over) = channel::<()>();
        let stopped = stop.clone();
        let body = move || {
            let _ending = ending;
            let mut source = match open() {
                Ok(source) => source,
                Err(why) => {
                    let _ = started.send(Err(why));
                    return;
                }
            };
            let mut has_started = false;
            while !stopped.load(Ordering::Relaxed) {
                let mut on_picture = |picture: Picture<'_>| {
                    if !stopped.load(Ordering::Relaxed) {
                        on_seen(Seen::Picture(picture));
                    }
                };
                match source.next(&mut on_picture) {
                    Ok(true) if !has_started => {
                        has_started = true;
                        let _ = started.send(Ok(()));
                    }
                    Ok(_) => {}
                    Err(why) if !has_started => {
                        let _ = started.send(Err(why));
                        return;
                    }
                    Err(_) => return on_seen(Seen::Lost),
                }
            }
        };
        let thread = thread::Builder::new().name("camera".into()).spawn(body);
        thread.map_err(|why| Error::Other(why.to_string()))?;
        // From here on it's stopped however this ends.
        let filming = Self { stop, over };
        let silent = |_| Error::Other("it gives no pictures".into());
        wait.recv_timeout(WAKING).map_err(silent)??;
        Ok(filming)
    }
}

impl Drop for Filming {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // So that its light's off, and it can be turned on again at once.
        let _ = self.over.recv_timeout(ENDING);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::RecvTimeoutError;

    use super::*;

    /// Gives as many pictures as this, and is gone then.
    struct Pretend(u32);

    impl Source for Pretend {
        fn next(&mut self, on_picture: &mut dyn FnMut(Picture<'_>)) -> Result<bool, Error> {
            thread::sleep(Duration::from_millis(5));
            self.0 = self.0.checked_sub(1).ok_or(Error::NoCamera)?;
            on_picture(Picture { size: (2, 2), brightness: &[16; 4], colour: &[128; 2], row: 2 });
            Ok(true)
        }
    }

    fn film(
        open: impl FnOnce() -> Result<Pretend, Error> + Send + 'static,
    ) -> (Result<Filming, Error>, Receiver<bool>) {
        let (say, said) = channel();
        let on_seen = move |seen: Seen| {
            let _ = say.send(matches!(seen, Seen::Picture(_)));
        };
        (Filming::with(open, on_seen), said)
    }

    #[test]
    fn it_ends_when_its_dropped() {
        let (filming, said) = film(|| Ok(Pretend(u32::MAX)));
        let filming = filming.unwrap();
        assert_eq!(said.recv(), Ok(true));
        drop(filming);
        while let Ok(is_picture) = said.try_recv() {
            assert!(is_picture, "it wasn't lost");
        }
        assert_eq!(said.recv_timeout(ENDING), Err(RecvTimeoutError::Disconnected));
    }

    #[test]
    fn its_said_when_its_lost_or_there_is_none() {
        let (filming, said) = film(|| Ok(Pretend(3)));
        let filming = filming.unwrap();
        assert_eq!(said.iter().collect::<Vec<_>>(), [true, true, true, false]);
        drop(filming);
        let (filming, said) = film(|| Err(Error::Busy));
        assert_eq!(filming.err(), Some(Error::Busy));
        assert_eq!(said.recv().ok(), None);
        // Gone before it gave anything.
        assert_eq!(film(|| Ok(Pretend(0))).0.err(), Some(Error::NoCamera));
    }
}
