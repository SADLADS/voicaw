//! Has a PDF's pages drawn, a part at a time, and read, on a thread of its own: always what's wanted most.

use std::collections::VecDeque;
use std::mem;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use voicaw_pdf::{Document, Error, Heading, Link, Part, Size, Stopper, Text};
use zeroize::Zeroizing;

/// Something nobody waits for any more may finish if it's nearly there.
pub const PATIENCE: Duration = Duration::from_millis(250);

pub struct Drawn {
    pub part: Part,
    /// None if it can't be drawn: the page takes too long, or too much memory.
    pub pixels: Option<Vec<u8>>,
}

/// What's on a page, besides what it looks like.
pub struct Page {
    pub text: Text,
    pub links: Vec<Link>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The list of its own parts.
    Contents,
    Page(usize),
}

pub enum Told {
    Drawn(Drawn),
    Contents(Vec<Heading>),
    /// None if it can't be read.
    Page(usize, Option<Page>),
}

#[derive(Clone, Copy, PartialEq)]
enum Doing {
    Drawing(Part),
    Answering(Ask),
}

struct Work {
    /// The most wanted last.
    wanted: Vec<Part>,
    /// For when there's nothing to draw. The most wanted first.
    asked: VecDeque<Ask>,
    now: Option<(Doing, Instant)>,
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
    pub fn open(
        pdf: Arc<Vec<u8>>,
        password: Zeroizing<String>,
    ) -> Result<(Self, UnboundedReceiver<Told>), Error> {
        let document = Document::open(&pdf, &password)?;
        let sizes = document.pages().to_vec();
        let work = Work {
            wanted: Vec::new(),
            asked: VecDeque::new(),
            now: None,
            stopper: document.stopper(),
            stopped: false,
            closed: false,
        };
        let shared = Arc::new(Shared { work: Mutex::new(work), wake: Condvar::new() });
        let (to, told) = unbounded();
        let for_thread = shared.clone();
        thread::Builder::new().name("pdf".into()).spawn(move || {
            run(&for_thread, document, &to, || Document::open(&pdf, &password));
        })?;
        Ok((Self { shared, sizes }, told))
    }

    /// What to draw from now on, instead of what was asked for before. The most wanted first.
    /// True if it's still busy with something else: ask again after [`PATIENCE`].
    pub fn want(&self, mut parts: Vec<Part>) -> bool {
        parts.reverse();
        let mut work = self.shared.work();
        let unwanted = work.now.filter(|(doing, _)| match doing {
            Doing::Drawing(part) => !parts.contains(part),
            Doing::Answering(_) => true,
        });
        work.wanted = parts;
        if let Some((Doing::Drawing(part), _)) = work.now {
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

    /// Before what was asked for already.
    pub fn ask(&self, ask: Ask) {
        let mut work = self.shared.work();
        if work.now.is_some_and(|(doing, _)| doing == Doing::Answering(ask)) {
            return;
        }
        work.asked.retain(|other| *other != ask);
        work.asked.push_front(ask);
        drop(work);
        self.shared.wake.notify_one();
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
    to: &UnboundedSender<Told>,
    open: impl Fn() -> Result<Document, Error>,
) {
    loop {
        let mut work = shared.work();
        let doing = loop {
            if work.closed {
                return;
            }
            let wanted = work.wanted.pop().map(Doing::Drawing);
            match wanted.or_else(|| work.asked.pop_front().map(Doing::Answering)) {
                Some(doing) => break doing,
                None => {
                    work = shared.wake.wait(work).unwrap_or_else(PoisonError::into_inner);
                }
            }
        };
        work.now = Some((doing, Instant::now()));
        drop(work);

        let (told, is_done) = match doing {
            Doing::Drawing(part) => {
                let pixels = document.draw(part).ok();
                let is_done = pixels.is_some();
                (Told::Drawn(Drawn { part, pixels }), is_done)
            }
            Doing::Answering(Ask::Contents) => {
                let contents = document.contents();
                let is_done = contents.is_ok();
                (Told::Contents(contents.unwrap_or_default()), is_done)
            }
            Doing::Answering(Ask::Page(page)) => {
                let read = document.read(page).ok().map(|(text, links)| Page { text, links });
                let is_done = read.is_some();
                (Told::Page(page, read), is_done)
            }
        };

        let mut work = shared.work();
        work.now = None;
        let stopped = mem::take(&mut work.stopped);
        if work.closed {
            return;
        }
        if let (Doing::Answering(ask), true, false) = (doing, stopped, is_done) {
            // Something had to be drawn first.
            work.asked.push_back(ask);
        }
        drop(work);
        if stopped || !is_done {
            let Ok(again) = open() else { return };
            document = again;
            shared.work().stopper = document.stopper();
        }
        if is_done || !stopped {
            let _ = to.unbounded_send(told);
        }
    }
}
