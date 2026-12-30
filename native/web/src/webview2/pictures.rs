//! Pictures of what Windows would draw for us, without it being anywhere on the screen.

use std::sync::Arc;

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::UI::Composition::Visual;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::core::{Error, Interface, Result};

use super::during;

/// One that's being shown to us, one that's waiting, and one to spare.
const WAITING: i32 = 3;
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

pub struct Pictures {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shared: IDirect3DDevice,
    visual: Visual,
    on_change: OnChange,
    taken: Taken,
    /// The last one's copy, where the processor can read it.
    here: Option<(ID3D11Texture2D, u32, u32)>,
}

/// On another thread, whenever there's another picture.
type OnChange = Arc<dyn Fn() + Send + Sync>;

/// Pictures of one size.
struct Taken {
    frames: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
}

impl Taken {
    fn start(
        shared: &IDirect3DDevice,
        visual: &Visual,
        size: SizeInt32,
        on_change: OnChange,
    ) -> std::result::Result<Self, String> {
        let item =
            GraphicsCaptureItem::CreateFromVisual(visual).map_err(during("a visual's pictures"))?;
        let frames = Direct3D11CaptureFramePool::CreateFreeThreaded(shared, FORMAT, WAITING, size)
            .map_err(during("room for them"))?;
        frames
            .FrameArrived(&TypedEventHandler::new(move |_, _| {
                on_change();
                Ok(())
            }))
            .map_err(during("hearing of them"))?;
        let session = frames.CreateCaptureSession(&item).map_err(during("taking them"))?;
        // Older ones than Windows 11 always have a yellow line round it: out of sight too.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(false);
        session.StartCapture().map_err(during("starting to"))?;
        Ok(Self { frames, session, size })
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.frames.Close();
    }
}

fn made<T>(thing: Option<T>) -> Result<T> {
    thing.ok_or_else(Error::empty)
}

impl Pictures {
    pub fn of(
        visual: &Visual,
        size: SizeInt32,
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> std::result::Result<Self, String> {
        let begun = |kind| {
            let (mut device, mut context) = (None, None);
            unsafe {
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            }?;
            Ok::<_, Error>((made(device)?, made(context)?))
        };
        // Without a graphics card, Windows does it on the processor.
        let (device, context) = begun(D3D_DRIVER_TYPE_HARDWARE)
            .or_else(|_| begun(D3D_DRIVER_TYPE_WARP))
            .map_err(during("Direct3D"))?;
        let shared: IDirect3DDevice = device
            .cast::<IDXGIDevice>()
            .and_then(|device| unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device) }?.cast())
            .map_err(during("sharing Direct3D"))?;
        let on_change: OnChange = Arc::new(on_change);
        let taken = Taken::start(&shared, visual, size, on_change.clone())?;
        Ok(Self { device, context, shared, visual: visual.clone(), on_change, taken, here: None })
    }

    /// From now on they're of another size. They're begun again, as what's taken doesn't grow with the visual.
    pub fn resize(&mut self, size: SizeInt32) -> std::result::Result<(), String> {
        if size != self.taken.size {
            self.taken = Taken::start(&self.shared, &self.visual, size, self.on_change.clone())?;
        }
        Ok(())
    }

    /// The newest, if there's one that wasn't given yet: its pixels, blue, green, red and one more, and its size.
    pub fn newest(&mut self) -> Result<Option<(Vec<u8>, u16, u16)>> {
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        // The ones before go back to Windows, to be used again.
        while let Ok(frame) = self.taken.frames.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return Ok(None) };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
        self.read(&texture).map(Some)
    }

    fn read(&mut self, texture: &ID3D11Texture2D) -> Result<(Vec<u8>, u16, u16)> {
        let (width, height) = (self.taken.size.Width as u32, self.taken.size.Height as u32);
        let here = match self.here.take() {
            Some((here, wide, high)) if (wide, high) == (width, height) => here,
            _ => {
                let mut about = D3D11_TEXTURE2D_DESC::default();
                unsafe { texture.GetDesc(&mut about) };
                about.Width = width;
                about.Height = height;
                about.Usage = D3D11_USAGE_STAGING;
                about.BindFlags = 0;
                about.MiscFlags = 0;
                about.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut here = None;
                unsafe { self.device.CreateTexture2D(&about, None, Some(&mut here)) }?;
                made(here)?
            }
        };
        let row = width as usize * 4;
        let mut pixels = Vec::with_capacity(row * height as usize);
        unsafe {
            self.context.CopyResource(&here, texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&here, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let first = mapped.pData.cast::<u8>().cast_const();
            for at in 0..height as usize {
                let start = first.add(at * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, row));
            }
            self.context.Unmap(&here, 0);
        }
        self.here = Some((here, width, height));
        Ok((pixels, width as u16, height as u16))
    }
}
