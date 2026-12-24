//! Pictures of a screen or window, as it changes.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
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

use crate::drawing::Drawing;
use crate::{Error, Id, Picture, Quality};

/// Pictures come until this is dropped.
pub struct Sharing {
    says: Sender<Said>,
    /// Ends when the thread has.
    over: Receiver<()>,
}

enum Said {
    Changed,
    /// The window was closed, or the screen's gone.
    Closed,
    Stop,
}

/// One that's being shown to us, one that's waiting for its turn, and one to spare: without room, Windows
/// leaves changes out, and the last one has to be seen.
const WAITING: i32 = 3;
/// A picture that doesn't change is given again this often, for those who've just started watching.
const AGAIN: Duration = Duration::from_secs(1);
/// How long the end may take.
const ENDING: Duration = Duration::from_millis(500);

impl Sharing {
    /// `on_picture` is called on a thread of its own, which may take its time: pictures it's too slow for are
    /// left out. It's dropped when there's nothing more to come, by itself if the window's closed.
    pub fn start(
        what: Id,
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    ) -> std::result::Result<Self, Error> {
        let (says, said) = channel();
        let (started, wait) = sync_channel(1);
        let (ending, over) = channel::<()>();
        let theirs = says.clone();
        let body = move || {
            let _ending = ending;
            match Watch::start(what, quality, theirs) {
                Ok(mut watch) => {
                    let _ = started.send(Ok(()));
                    // A graphics card that's gone ends it, like a window that's gone.
                    let _ = watch.run(&said, on_picture);
                }
                Err(error) => _ = started.send(Err(error)),
            }
        };
        let thread = thread::Builder::new().name("screen".into()).spawn(body);
        thread.map_err(|error| Error::Other(error.into()))?;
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

struct Watch {
    drawing: Drawing,
    device: IDirect3DDevice,
    quality: Quality,
    frames: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// Being told ends with it.
    _item: GraphicsCaptureItem,
    /// Of the textures.
    size: SizeInt32,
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
        let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
        let frames =
            Direct3D11CaptureFramePool::CreateFreeThreaded(&device, format, WAITING, size)?;
        let closed = says.clone();
        item.Closed(&TypedEventHandler::new(move |_, _| {
            let _ = closed.send(Said::Closed);
            Ok(())
        }))?;
        frames.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = says.send(Said::Changed);
            Ok(())
        }))?;
        let session = frames.CreateCaptureSession(&item)?;
        // The yellow line round it, which older ones than Windows 11 always have.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok(Self { drawing, device, quality, frames, session, _item: item, size })
    }

    fn run(
        &mut self,
        said: &Receiver<Said>,
        mut on_picture: impl FnMut(Picture<'_>),
    ) -> Result<()> {
        let every = Duration::from_secs(1) / self.quality.per_second.max(1);
        // The newest, until it's its turn.
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        // When the next may be given.
        let mut turn = Instant::now();
        loop {
            let until = if newest.is_some() { turn } else { turn + AGAIN };
            match said.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Said::Changed) => {
                    // The one before goes back to Windows, to be used again.
                    while let Ok(frame) = self.frames.TryGetNextFrame() {
                        newest = Some(frame);
                    }
                }
                Ok(Said::Closed | Said::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    return Ok(());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            if now < until {
                continue;
            }
            let frame = newest.take();
            if let Some(frame) = &frame {
                self.draw(frame)?;
            }
            self.drawing.read(now, &mut on_picture)?;
            // Only now, as the graphics card may have been using it until then.
            if let Some(frame) = frame {
                self.follow(frame.ContentSize()?)?;
            }
            // Not from now, or each would be a little later than the last. But none to catch up on.
            turn += every;
            if turn < now {
                turn = now + every;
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
            let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
            self.frames.Recreate(&self.device, format, WAITING, size)?;
        }
        Ok(())
    }
}

/// The size to send: the same shape, no higher than `height`, and even.
fn fitted((width, height): (u32, u32), limit: Option<u32>) -> (u32, u32) {
    let smaller = limit.map_or(1., |limit| (f64::from(limit) / f64::from(height)).min(1.));
    let even = |length: u32| ((f64::from(length) * smaller / 2.).round() as u32 * 2).max(2);
    (even(width), even(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits() {
        assert_eq!(fitted((3840, 2160), Some(1080)), (1920, 1080));
        assert_eq!(fitted((3440, 1440), Some(720)), (1720, 720));
        assert_eq!(fitted((800, 601), Some(1080)), (800, 602));
        assert_eq!(fitted((801, 600), None), (802, 600));
        assert_eq!(fitted((1, 1), None), (2, 2));
    }
}
