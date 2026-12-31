//! Pictures of a screen or window, as it changes.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::core::{Interface, Result};

use super::drawing::Drawing;
use super::game::{Frame, Game, Over};
use crate::told::Told;
use crate::{AGAIN, ENDING, Error, Id, Picture, Quality, Unhooked, fitted};

/// Pictures come until this is dropped.
pub struct Sharing {
    says: Sender<Said>,
    /// Ends when the thread has.
    over: Receiver<()>,
}

pub(super) enum Said {
    Changed,
    Game(Told),
    Stop,
}

/// What's to be drawn next.
enum Next {
    Window(Direct3D11CaptureFrame),
    Game(Frame),
}

type OnTrouble = Box<dyn FnMut(Unhooked) + Send>;

/// One that's being shown to us, one that's waiting for its turn, and one to spare: without room, Windows
/// leaves changes out, and the last one has to be seen.
const WAITING: i32 = 3;
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

impl Sharing {
    /// `on_picture` is called on a thread of its own, which may take its time: pictures it's too slow for are
    /// left out. It's dropped when there's nothing more to come, by itself if the window's closed.
    pub fn start(
        what: Id,
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    ) -> std::result::Result<Self, Error> {
        Self::begin(what, None, quality, on_picture)
    }

    /// A game's window, and then in its place the game's own pictures, with what's in the folder `files`. If they
    /// can't be had it stays the window, and `on_trouble` hears why, on the same thread.
    pub fn start_game(
        window: isize,
        files: PathBuf,
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
        on_trouble: impl FnMut(Unhooked) + Send + 'static,
    ) -> std::result::Result<Self, Error> {
        let game = Some((window, files, Box::new(on_trouble) as OnTrouble));
        Self::begin(Id::Window(window), game, quality, on_picture)
    }

    fn begin(
        what: Id,
        game: Option<(isize, PathBuf, OnTrouble)>,
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    ) -> std::result::Result<Self, Error> {
        let (says, said) = channel();
        let (started, wait) = sync_channel(1);
        let (ending, over) = channel::<()>();
        let theirs = says.clone();
        let body = move || {
            let _ending = ending;
            match Watch::start(what, quality, theirs.clone()) {
                Ok(mut watch) => {
                    let _ = started.send(Ok(()));
                    if let Some((window, files, on_trouble)) = game {
                        watch.on_trouble = on_trouble;
                        match Game::start(window, &files, quality.per_second, theirs) {
                            Ok(game) => watch.game = Some(game),
                            Err(why) => (watch.on_trouble)(why),
                        }
                    }
                    // A graphics card that's gone ends it, like a window that's gone.
                    let _ = watch.run(&said, on_picture);
                }
                Err(error) => _ = started.send(Err(error)),
            }
        };
        let thread = thread::Builder::new().name("screen".into()).spawn(body);
        thread.map_err(|error| Error::Other(error.to_string()))?;
        wait.recv().unwrap_or(Err(Error::Gone))?;
        Ok(Self { says, over })
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        let _ = self.says.send(Said::Stop);
        // So that nothing's seen after.
        let _ = self.over.recv_timeout(ENDING);
    }
}

/// The game has, and what's shared with it.
struct Ended;

struct Watch {
    what: Id,
    drawing: Drawing,
    device: IDirect3DDevice,
    quality: Quality,
    frames: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// Of the textures.
    size: SizeInt32,
    game: Option<Game>,
    on_trouble: OnTrouble,
}

impl Drop for Watch {
    fn drop(&mut self) {
        // They'd go on until Windows clears up.
        let _ = self.session.Close();
        let _ = self.frames.Close();
    }
}

impl Watch {
    fn start(what: Id, quality: Quality, says: Sender<Said>) -> std::result::Result<Self, Error> {
        // For the life of the program, so that no thread has to say it will use COM.
        unsafe { CoIncrementMTAUsage() }?;
        let item = what.item()?;
        let drawing = Drawing::new()?;
        let shared: IDXGIDevice = drawing.device.cast()?;
        let device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&shared) }?.cast()?;
        let size = item.Size()?;
        let frames =
            Direct3D11CaptureFramePool::CreateFreeThreaded(&device, FORMAT, WAITING, size)?;
        frames.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = says.send(Said::Changed);
            Ok(())
        }))?;
        let session = frames.CreateCaptureSession(&item)?;
        // The yellow line round it, which older ones than Windows 11 always have.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        let (game, on_trouble) = (None, Box::new(|_| {}));
        Ok(Self { what, drawing, device, quality, frames, session, size, game, on_trouble })
    }

    fn run(
        &mut self,
        said: &Receiver<Said>,
        mut on_picture: impl FnMut(Picture<'_>),
    ) -> Result<()> {
        let every = Duration::from_secs(1) / self.quality.per_second.max(1);
        // The newest, until it's its turn.
        let mut newest: Option<Next> = None;
        // When the next may be given.
        let mut turn = Instant::now();
        loop {
            let until = if newest.is_some() { turn } else { turn + AGAIN };
            match said.recv_timeout(until.saturating_duration_since(Instant::now())) {
                // Once there's the game itself, its window doesn't count.
                Ok(Said::Changed) if !self.has_game() => {
                    // The one before goes back to Windows, to be used again.
                    while let Ok(frame) = self.frames.TryGetNextFrame() {
                        newest = Some(Next::Window(frame));
                    }
                }
                Ok(Said::Changed) => {}
                Ok(Said::Game(told)) => match self.hear(told) {
                    Ok(Some(frame)) => newest = Some(Next::Game(frame)),
                    Ok(None) => {}
                    Err(Ended) => return Ok(()),
                },
                Ok(Said::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    return Ok(());
                }
                // Windows has an event for this too, but not for a thread that doesn't hear windows' messages.
                Err(RecvTimeoutError::Timeout)
                    if newest.is_none() && !self.has_game() && !self.what.is_there() =>
                {
                    return Ok(());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.game.take_if(|game| game.is_late()).is_some() {
                (self.on_trouble)(Unhooked::Failed);
            }
            let now = Instant::now();
            if now < until {
                continue;
            }
            let frame = newest.take();
            match &frame {
                Some(Next::Window(frame)) => self.draw(frame)?,
                Some(Next::Game(Frame { texture, size, .. })) => {
                    self.drawing.draw(texture, *size, fitted(*size, self.quality.height))?;
                }
                None => {}
            }
            self.drawing.read(now, &mut on_picture)?;
            // Only now, as the graphics card may have been using it until then.
            if let Some(Next::Window(frame)) = frame {
                self.follow(frame.ContentSize()?)?;
            }
            // Not from now, or each would be a little later than the last. But none to catch up on.
            turn += every;
            if turn < now {
                turn = now + every;
            }
        }
    }

    fn has_game(&self) -> bool {
        self.game.as_ref().is_some_and(|game| game.is_seen)
    }

    fn hear(&mut self, told: Told) -> std::result::Result<Option<Frame>, Ended> {
        let had = self.has_game();
        // One that's been given up may still have had something to say.
        let Some(game) = &mut self.game else { return Ok(None) };
        match game.hear(told, &self.drawing.device) {
            Ok(frame) => {
                if frame.is_some() && !had {
                    let _ = self.session.Close();
                }
                Ok(frame)
            }
            Err(Over(why)) => {
                self.game = None;
                if let Some(why) = why {
                    (self.on_trouble)(if had { Unhooked::Lost } else { why });
                }
                if had { Err(Ended) } else { Ok(None) }
            }
        }
    }

    fn draw(&mut self, frame: &Direct3D11CaptureFrame) -> Result<()> {
        let now = frame.ContentSize()?;
        // A window that's grown is cut off by the texture, until the next one.
        let size = (now.Width.min(self.size.Width), now.Height.min(self.size.Height));
        let size = (size.0.max(1) as u32, size.1.max(1) as u32);
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture = unsafe { access.GetInterface() }?;
        self.drawing.draw(&texture, size, fitted(size, self.quality.height))
    }

    /// Textures of the window's new size, if it has one. Windows gives another picture then.
    fn follow(&mut self, size: SizeInt32) -> Result<()> {
        let size = SizeInt32 { Width: size.Width.max(1), Height: size.Height.max(1) };
        if size != self.size {
            self.size = size;
            self.frames.Recreate(&self.device, FORMAT, WAITING, size)?;
        }
        Ok(())
    }
}
