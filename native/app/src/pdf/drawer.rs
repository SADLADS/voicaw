//! Has a PDF's pages drawn, a part at a time, on a thread of its own: always the one wanted most.

use std::mem;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use voicaw_pdf::{Document, Error, Part, Size, Stopper};

/// Something nobody waits for any more may finish if it's nearly there.
pub const PATIENCE: Duration = Duration::from_millis(250);

pub struct Drawn {
    pub part: Part,
    /// None if it can't be drawn: the page takes too long, or too much memory.
    pub pixels: Option<Vec<u8>>,
}

struct Work {
    /// The most wanted last.
    wanted: Vec<Part>,
    now: Option<(Part, Instant)>,
    stopper: Stopper,
    /// It was us who stopped it: nothing's wrong with the page.
    stopped: bool,
    closed: bool,
}

struct Shared {
    work: Mutex<Work>,
    wake: Condvar,
}

impl Shared {
    fn work(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Drawer {
    shared: Arc<Shared>,
    pub sizes: Vec<Size>,
}

impl Drawer {
    /// Takes a moment: not for the window's thread.
    pub fn open(pdf: Vec<u8>, password: String) -> Result<(Self, UnboundedReceiver<Drawn>), Error> {
        let document = Document::open(&pdf, &password)?;
        let sizes = document.pages().to_vec();
        let work = Work {
            wanted: Vec::new(),
            now: None,
            stopper: document.stopper(),
            stopped: false,
            closed: false,
        };
        let shared = Arc::new(Shared { work: Mutex::new(work), wake: Condvar::new() });
        let (to, drawn) = unbounded();
        let for_thread = shared.clone();
        thread::Builder::new().name("pdf".into()).spawn(move || {
            run(&for_thread, document, &to, || Document::open(&pdf, &password));
        })?;
        Ok((Self { shared, sizes }, drawn))
    }

    /// What to draw from now on, instead of what was asked for before. The most wanted first.
    /// True if it's still busy with something else: ask again after [`PATIENCE`].
    pub fn want(&self, mut parts: Vec<Part>) -> bool {
        parts.reverse();
        let mut work = self.shared.work();
        let unwanted = work.now.filter(|(part, _)| !parts.contains(part));
        work.wanted = parts;
        if let Some((part, _)) = work.now {
            work.wanted.retain(|wanted| *wanted != part);
        }
        if let Some((_, since)) = unwanted
            && since.elapsed() >= PATIENCE
            && !work.wanted.is_empty()
        {
            work.stopped = true;
            work.stopper.stop();
        }
        let busy = unwanted.is_some() && !work.wanted.is_empty() && !work.stopped;
        drop(work);
        self.shared.wake.notify_one();
        busy
    }
}

impl Drop for Drawer {
    fn drop(&mut self) {
        let mut work = self.shared.work();
        work.closed = true;
        work.stopper.stop();
        drop(work);
        self.shared.wake.notify_one();
    }
}

fn run(
    shared: &Shared,
    mut document: Document,
    to: &UnboundedSender<Drawn>,
    open: impl Fn() -> Result<Document, Error>,
) {
    loop {
        let mut work = shared.work();
        let part = loop {
            if work.closed {
                return;
            }
            match work.wanted.pop() {
                Some(part) => break part,
                None => {
                    work = shared.wake.wait(work).unwrap_or_else(PoisonError::into_inner);
                }
            }
        };
        work.now = Some((part, Instant::now()));
        drop(work);

        let drawn = document.draw(part).ok();

        let mut work = shared.work();
        work.now = None;
        let stopped = mem::take(&mut work.stopped);
        if work.closed {
            return;
        }
        drop(work);
        if stopped || drawn.is_none() {
            let Ok(again) = open() else { return };
            document = again;
            shared.work().stopper = document.stopper();
        }
        if drawn.is_some() || !stopped {
            let _ = to.unbounded_send(Drawn { part, pixels: drawn });
        }
    }
}
