//! A game's own pictures, which also move when it has the whole screen to itself (`electron/gameCapture.js`): `voicaw-capture.exe`
//! has OBS's hook copy them inside the game, and gives them to us as textures.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Device1, ID3D11Texture2D};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::Interface;

use super::sharing::Said;
use crate::Unhooked;
use crate::told::{Told, why};

const PROGRAM: &str = "voicaw-capture.exe";
/// OBS's, which it needs beside it.
const FILES: [&str; 6] = [
    "graphics-hook64.dll",
    "graphics-hook32.dll",
    "inject-helper64.exe",
    "inject-helper32.exe",
    "get-graphics-offsets64.exe",
    "get-graphics-offsets32.exe",
];
/// Longer than it waits itself, for the game to load the hook and to draw.
const STARTING: Duration = Duration::from_secs(60);
/// How long it may take to end by itself.
const LEAVING: Duration = Duration::from_secs(3);

/// Whether games' own pictures can be had, with what's in that folder.
pub fn can_look_into_games(files: &Path) -> bool {
    files.join(PROGRAM).is_file() && FILES.iter().all(|file| files.join(file).is_file())
}

/// It ends when this is dropped.
pub(super) struct Game {
    helper: Helper,
    set: Option<Set>,
    /// When the first picture has to be there.
    until: Instant,
    pub(super) is_seen: bool,
}

struct Set {
    number: u32,
    size: (u32, u32),
    textures: Vec<ID3D11Texture2D>,
    /// The hook tells of its texture before the game's first picture is in it, so the first copy of it may be black.
    is_drawn: bool,
}

/// One of the game's pictures. The helper may use its texture again once this is dropped.
pub(super) struct Frame {
    pub(super) texture: ID3D11Texture2D,
    pub(super) size: (u32, u32),
    place: (u32, usize),
    words: Words,
}

impl Drop for Frame {
    fn drop(&mut self) {
        say(&self.words, &format!("free {} {}", self.place.0, self.place.1));
    }
}

/// There's no more of the game: it's closed, or this is why.
pub(super) struct Over(pub(super) Option<Unhooked>);

type Words = Rc<RefCell<ChildStdin>>;

/// One that's gone is noticed by its silence.
fn say(words: &Words, line: &str) {
    let _ = writeln!(words.borrow_mut(), "{line}");
}

struct Helper {
    words: Words,
    child: Option<Child>,
}

impl Helper {
    fn start(command: &mut Command, says: Sender<Said>) -> std::io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()?;
        let gone = || std::io::Error::from(std::io::ErrorKind::BrokenPipe);
        let words = Rc::new(RefCell::new(child.stdin.take().ok_or_else(gone)?));
        let heard = child.stdout.take().ok_or_else(gone)?;
        let helper = Self { words, child: Some(child) };
        thread::Builder::new().name("game".into()).spawn(move || {
            for line in BufReader::new(heard).lines().map_while(Result::ok) {
                if let Some(told) = Told::read(&line)
                    && says.send(Said::Game(told)).is_err()
                {
                    return;
                }
            }
            // After anything it had to say itself.
            let _ = says.send(Said::Game(Told::Error { code: "helper_failed".into() }));
        })?;
        Ok(helper)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // It takes its hook out of the game.
        say(&self.words, "stop");
        let Some(mut child) = self.child.take() else { return };
        thread::spawn(move || {
            let until = Instant::now() + LEAVING;
            while Instant::now() < until {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

impl Game {
    pub(super) fn start(
        window: isize,
        files: &Path,
        per_second: u32,
        says: Sender<Said>,
    ) -> Result<Self, Unhooked> {
        let mut command = Command::new(files.join(PROGRAM));
        command.args(["--hwnd", &window.to_string()]);
        command.args(["--parent", &std::process::id().to_string()]);
        command.arg("--dir").arg(files);
        command.args(["--fps", &per_second.to_string()]);
        let helper = Helper::start(&mut command, says).map_err(|_| Unhooked::Failed)?;
        Ok(Self { helper, set: None, until: Instant::now() + STARTING, is_seen: false })
    }

    pub(super) fn is_late(&self) -> bool {
        !self.is_seen && Instant::now() > self.until
    }

    pub(super) fn hear(
        &mut self,
        told: Told,
        device: &ID3D11Device,
    ) -> Result<Option<Frame>, Over> {
        match told {
            Told::Ready { set, width, height, handles } => {
                let opened = open(device, &handles).ok().filter(|_| width > 0 && height > 0);
                // Most likely the game draws on another graphics card.
                let textures = opened.ok_or(Over(Some(Unhooked::Unsupported)))?;
                let new = Set { number: set, size: (width, height), textures, is_drawn: false };
                if let Some(old) = self.set.replace(new) {
                    say(&self.helper.words, &format!("retire {}", old.number));
                }
            }
            Told::Frame { set, slot } => {
                let found = match &mut self.set {
                    Some(now) if now.number == set => {
                        let was_drawn = std::mem::replace(&mut now.is_drawn, true);
                        let texture = now.textures.get(slot).cloned();
                        texture.filter(|_| was_drawn).map(|texture| (texture, now.size))
                    }
                    _ => None,
                };
                let Some((texture, size)) = found else {
                    say(&self.helper.words, &format!("free {set} {slot}"));
                    return Ok(None);
                };
                self.is_seen = true;
                return Ok(Some(Frame {
                    texture,
                    size,
                    place: (set, slot),
                    words: self.helper.words.clone(),
                }));
            }
            Told::Error { code } => return Err(Over(Some(why(&code)))),
            Told::Stopped => return Err(Over(None)),
            Told::Other => {}
        }
        Ok(None)
    }
}

/// The handles stay the helper's, which closes them.
fn open(device: &ID3D11Device, handles: &[u64]) -> windows::core::Result<Vec<ID3D11Texture2D>> {
    let device: ID3D11Device1 = device.cast()?;
    let open = |handle: &u64| unsafe { device.OpenSharedResource1(HANDLE(*handle as *mut _)) };
    handles.iter().map(open).collect()
}
