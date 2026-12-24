//! PDF pages, drawn with `hayro` in a process of their own: this program again, started to do only that.
//! A PDF is somebody else's file, and this way one that never finishes drawing, or fills the memory, ends
//! that process instead of the app. It's handed over in memory, never written to the disk.
//!
//! Nothing in a PDF is ever run or opened: `hayro` knows no scripts, forms to fill in, attached files or
//! addresses, only how a page looks.

mod drawing;
mod fonts;
mod limits;
mod links;
mod talk;
mod text;

use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::{env, fmt};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use talk::Request;

pub use drawing::serve;
pub use links::{Heading, Link, Target};
pub use text::{Findable, Line, Place, Point, Quad, Text, Wanted};

/// Given to this program, it's to call [`serve`] and nothing else.
pub const ARGUMENT: &str = "--draw-pdf";

/// More pages than this and it isn't opened.
pub const MOST_PAGES: usize = 10_000;

/// A page's size in points (72 to an inch), the way up it's read.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

/// Part of a page, in pixels at a scale (pixels to a point).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub page: usize,
    pub scale: f32,
    pub left: u32,
    pub top: u32,
    pub width: u16,
    pub height: u16,
}

/// Why a PDF wasn't opened or drawn.
#[derive(Debug)]
pub enum Error {
    /// It needs a password, or another one than was given.
    Password,
    /// Not a PDF, or too damaged.
    Unreadable,
    TooManyPages,
    /// It took too long or too much memory, or drawing it failed. This `Document` is over.
    Stopped(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Password => f.write_str("needs a password"),
            Self::Unreadable => f.write_str("not a PDF, or damaged"),
            Self::TooManyPages => f.write_str("too many pages"),
            Self::Stopped(error) => write!(f, "drawing stopped: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Stopped(error)
    }
}

/// An open PDF. Everything here waits for the other process, so not on the window's thread.
pub struct Document {
    process: Process,
    to: BufWriter<ChildStdin>,
    from: BufReader<ChildStdout>,
    pages: Vec<Size>,
}

/// Ended with the `Document`, whatever it's doing.
struct Process(Stopper);

impl Drop for Process {
    fn drop(&mut self) {
        self.0.stop();
        let _ = self.0.child().wait();
    }
}

/// Ends a [`Document`] from another thread, even while that one waits for it: it gets
/// [`Error::Stopped`].
#[derive(Clone)]
pub struct Stopper(Arc<Mutex<Child>>);

impl Stopper {
    fn child(&self) -> MutexGuard<'_, Child> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stop(&self) {
        // Already over is as good.
        let _ = self.child().kill();
    }
}

/// This program, even once an update has put another in its place.
fn this_program() -> io::Result<PathBuf> {
    if cfg!(target_os = "linux") { Ok("/proc/self/exe".into()) } else { env::current_exe() }
}

impl Document {
    pub fn open(pdf: &[u8], password: &str) -> Result<Self, Error> {
        Self::open_with(&this_program()?, pdf, password)
    }

    /// With another program to do the drawing.
    pub fn open_with(program: &Path, pdf: &[u8], password: &str) -> Result<Self, Error> {
        let mut child = Command::new(program)
            .arg(ARGUMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (to, from) = (child.stdin.take(), child.stdout.take());
        let process = Process(Stopper(Arc::new(Mutex::new(child))));
        let (Some(to), Some(from)) = (to, from) else {
            return Err(io::Error::other("no pipes").into());
        };
        let (mut to, mut from) = (BufWriter::new(to), BufReader::new(from));
        talk::say(&mut to, &talk::Open { password: password.into() }, pdf)?;
        let (opened, _): (talk::Opened, _) = talk::hear(&mut from)?;
        let pages = match opened {
            talk::Opened::Pages(pages) => pages,
            talk::Opened::NeedsPassword => return Err(Error::Password),
            talk::Opened::Unreadable => return Err(Error::Unreadable),
            talk::Opened::TooManyPages => return Err(Error::TooManyPages),
        };
        Ok(Self { process, to, from, pages })
    }

    /// Never empty.
    pub fn pages(&self) -> &[Size] {
        &self.pages
    }

    /// Its pixels, on white: rows from the top, each blue, green, red and 255.
    pub fn draw(&mut self, part: Part) -> Result<Vec<u8>, Error> {
        let ((), pixels) = self.ask(&Request::Draw(part))?;
        Ok(pixels)
    }

    /// The text on a page, and its links.
    pub fn read(&mut self, page: usize) -> Result<(Text, Vec<Link>), Error> {
        Ok(self.ask(&Request::Read(page))?.0)
    }

    /// The PDF's list of its own parts. Empty if it hasn't got one.
    pub fn contents(&mut self) -> Result<Vec<Heading>, Error> {
        Ok(self.ask(&Request::Contents)?.0)
    }

    fn ask<Answer: DeserializeOwned>(
        &mut self,
        request: &Request,
    ) -> Result<(Answer, Vec<u8>), Error> {
        talk::say(&mut self.to, request, &[])?;
        Ok(talk::hear(&mut self.from)?)
    }

    /// The process drawing it.
    pub fn process(&self) -> u32 {
        self.process.0.child().id()
    }

    pub fn stopper(&self) -> Stopper {
        self.process.0.clone()
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Document of {} pages", self.pages.len())
    }
}
