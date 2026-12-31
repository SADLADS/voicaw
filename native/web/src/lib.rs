//! A page of another site (YouTube's player) in the system's web view, in a process of its own: this program again,
//! started to do only that, and only while there's a player. The page is drawn out of sight and its pictures come here,
//! so the app draws them where it likes: cut off, scrolled, under a menu. The mouse and keys go the other way.
//!
//! That process is told an address and nothing else of ours. The page can't get at the app.

#[cfg(target_os = "linux")]
mod webkit;
#[cfg(windows)]
mod webview2;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, io};

use serde::{Deserialize, Serialize};
use voicaw_helper::Helper;

/// Given to this program, it's to call [`serve`] and nothing else.
pub const ARGUMENT: &str = "--web-player";

/// What's shown, and how large, in pixels. `scale`: how many of them are one of the page's.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: u16,
    pub height: u16,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mouse {
    Moved,
    Pressed,
    Released,
    Left,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
}

#[derive(Debug, Serialize, Deserialize)]
enum Ask {
    /// First of all.
    Open {
        address: String,
        referer: String,
        size: Size,
    },
    /// The last picture is drawn: the next may come.
    Next,
    Resize(Size),
    /// Where, in the picture's pixels. The left button's.
    Mouse {
        what: Mouse,
        x: f32,
        y: f32,
    },
    /// By GPUI's name for it ("k", "space", "left").
    Key {
        key: String,
        is_down: bool,
        held: Held,
    },
    Focus(bool),
    LeaveFullScreen,
    /// In the page, as if it were the page's own.
    Run {
        script: String,
        is_answered: bool,
    },
}

/// What comes from the page.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum News {
    /// With its pixels: rows from the top, each blue, green, red and 255.
    Picture {
        width: u16,
        height: u16,
    },
    /// Pressed, and leads elsewhere: for the browser. It's `http` or `https`.
    Link(String),
    FullScreen(bool),
    /// What a script came to, as JSON. `null` too if it went wrong.
    Answer(String),
    /// There's no web view on this computer, so there won't be anything. Why, for whoever looks into it.
    Unavailable(String),
}

/// The page ends with this. Nothing here waits for it long, but not on the window's thread all the same.
pub struct Player(voicaw_helper::Talking);

pub struct Hearing(voicaw_helper::Hearing);

/// This program, even once an update has put another in its place.
fn this_program() -> io::Result<PathBuf> {
    if cfg!(target_os = "linux") { Ok("/proc/self/exe".into()) } else { env::current_exe() }
}

impl Player {
    /// `referer`: the site that the page is told it's in.
    pub fn open(address: &str, referer: &str, size: Size) -> io::Result<(Self, Hearing)> {
        Self::open_with(&this_program()?, address, referer, size)
    }

    /// With another program to do it.
    pub fn open_with(
        program: &Path,
        address: &str,
        referer: &str,
        size: Size,
    ) -> io::Result<(Self, Hearing)> {
        let (to, from) = Helper::start(program.as_ref(), &[ARGUMENT])?.split();
        let mut player = Self(to);
        player.ask(&Ask::Open { address: address.into(), referer: referer.into(), size })?;
        Ok((player, Hearing(from)))
    }

    fn ask(&mut self, what: &Ask) -> io::Result<()> {
        self.0.say(what, &[])
    }

    /// Asks for another picture, once there's a new one. The first comes by itself.
    pub fn ask_next(&mut self) -> io::Result<()> {
        self.ask(&Ask::Next)
    }

    pub fn resize(&mut self, size: Size) -> io::Result<()> {
        self.ask(&Ask::Resize(size))
    }

    pub fn mouse(&mut self, what: Mouse, x: f32, y: f32) -> io::Result<()> {
        self.ask(&Ask::Mouse { what, x, y })
    }

    pub fn key(&mut self, key: &str, is_down: bool, held: Held) -> io::Result<()> {
        self.ask(&Ask::Key { key: key.into(), is_down, held })
    }

    pub fn focus(&mut self, is_focused: bool) -> io::Result<()> {
        self.ask(&Ask::Focus(is_focused))
    }

    pub fn leave_full_screen(&mut self) -> io::Result<()> {
        self.ask(&Ask::LeaveFullScreen)
    }

    /// Has the page do it.
    pub fn run(&mut self, script: &str) -> io::Result<()> {
        self.ask(&Ask::Run { script: script.into(), is_answered: false })
    }

    /// Has the page work it out: a [`News::Answer`] follows.
    pub fn ask_page(&mut self, script: &str) -> io::Result<()> {
        self.ask(&Ask::Run { script: script.into(), is_answered: true })
    }

    pub fn process(&self) -> u32 {
        self.0.id()
    }
}

impl Hearing {
    /// Waits for what's next, with a picture's pixels. An error: the page is over.
    pub fn hear(&mut self) -> io::Result<(News, Vec<u8>)> {
        self.0.hear()
    }
}

#[cfg(any(target_os = "linux", windows))]
/// `https://site.example` of an address there.
fn origin(address: &str) -> &str {
    let start = address.find("://").map_or(0, |at| at + 3);
    let length = address[start..].find(['/', '?', '#']).unwrap_or(address.len() - start);
    &address[..start + length]
}

/// The other process.
pub fn serve() -> ExitCode {
    #[cfg(target_os = "linux")]
    let served = webkit::serve();
    #[cfg(windows)]
    let served = webview2::serve();
    #[cfg(not(any(target_os = "linux", windows)))]
    let served = voicaw_helper::say(
        &mut io::stdout().lock(),
        &News::Unavailable("not made for this system".into()),
        &[],
    );
    if served.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
