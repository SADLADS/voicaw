//! Pictures as something changes, no more often than asked, on a thread of their own.

use std::os::fd::OwnedFd;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::nv12::Drawing;
use crate::{AGAIN, ENDING, Error, Id, Picture, Quality, pipewire, x11};

/// What's shared, whoever it's got from.
pub trait Watched {
    /// Draws it anew if it has changed, and says whether it has. An error ends it.
    fn look(&mut self) -> Result<bool, Error>;
    fn drawing(&self) -> &Drawing;
}

/// Pictures come until this is dropped.
pub struct Sharing {
    stop: Sender<()>,
    /// Ends when the thread has.
    over: Receiver<()>,
}

impl Sharing {
    /// `on_picture` is called on a thread of its own, which may take its time: pictures it's too slow for are
    /// left out. It's dropped when there's nothing more to come, by itself if the window's closed.
    pub fn start(
        what: Id,
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    ) -> Result<Self, Error> {
        Self::watch(move || x11::Watch::start(what, quality), quality, on_picture)
    }

    /// The same for what the desktop has asked the person for: where PipeWire is, and which node it is there.
    pub fn start_chosen(
        chosen: (OwnedFd, u32),
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    ) -> Result<Self, Error> {
        Self::watch(move || pipewire::Watch::start(chosen, quality), quality, on_picture)
    }

    fn watch<W: Watched>(
        begin: impl FnOnce() -> Result<W, Error> + Send + 'static,
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    ) -> Result<Self, Error> {
        let (stop, stopped) = channel();
        let (started, wait) = sync_channel(1);
        let (ending, over) = channel::<()>();
        let body = move || {
            let _ending = ending;
            match begin() {
                Ok(mut watched) => {
                    let _ = started.send(Ok(()));
                    run(&mut watched, quality.per_second, &stopped, on_picture);
                }
                Err(error) => _ = started.send(Err(error)),
            }
        };
        let thread = thread::Builder::new().name("screen".into()).spawn(body);
        thread.map_err(|error| Error::Other(error.to_string()))?;
        wait.recv().unwrap_or(Err(Error::Gone))?;
        Ok(Self { stop, over })
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        // So that nothing's seen after.
        let _ = self.over.recv_timeout(ENDING);
    }
}

/// Until it's stopped, or what's shared is gone.
fn run(
    watched: &mut impl Watched,
    per_second: u32,
    stopped: &Receiver<()>,
    mut on_picture: impl FnMut(Picture<'_>),
) {
    let every = Duration::from_secs(1) / per_second.max(1);
    let mut turn = Instant::now();
    let mut last = None;
    while let Err(RecvTimeoutError::Timeout) =
        stopped.recv_timeout(turn.saturating_duration_since(Instant::now()))
    {
        let now = Instant::now();
        let Ok(is_new) = watched.look() else { return };
        if is_new || last.is_some_and(|last| now - last >= AGAIN) {
            watched.drawing().give(now, &mut on_picture);
            last = Some(now);
        }
        // Not from now, or each would be a little later than the last. But none to catch up on.
        turn += every;
        if turn < now {
            turn = now + every;
        }
    }
}
