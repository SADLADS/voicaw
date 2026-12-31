//! The graphics card's part: makes a picture smaller and turns it into what a call sends, so that only that has
//! to be fetched from it.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use std::time::Instant;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_SAMPLE_DESC,
};
use windows::core::{Error, PCSTR, Result, s};

use crate::Picture;

pub(crate) struct Drawing {
    pub(crate) device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// Which of the texture is the picture, for the shaders.
    about: ID3D11Buffer,
    brightness: ID3D11PixelShader,
    colour: ID3D11PixelShader,
    planes: Option<Planes>,
}

/// What's drawn to, for one size of picture.
struct Planes {
    width: u32,
    height: u32,
    brightness: Plane,
    colour: Plane,
}

struct Plane {
    drawn: ID3D11Texture2D,
    target: ID3D11RenderTargetView,
    /// The same, where the processor can read it.
    here: ID3D11Texture2D,
    width: u32,
    height: u32,
}

/// What Windows gives when it says it's done.
fn made<T>(thing: Option<T>) -> Result<T> {
    thing.ok_or_else(Error::empty)
}

fn compiled(name: PCSTR, kind: PCSTR) -> Result<ID3DBlob> {
    let text = include_str!("convert.hlsl");
    let mut code = None;
    let (source, length) = (text.as_ptr().cast(), text.len());
    let best = D3DCOMPILE_OPTIMIZATION_LEVEL3;
    unsafe { D3DCompile(source, length, None, None, None, name, kind, best, 0, &mut code, None) }?;
    made(code)
}

fn bytes(code: &ID3DBlob) -> &[u8] {
    // SAFETY: they're the blob's for as long as it's there, and it's never written to.
    unsafe { std::slice::from_raw_parts(code.GetBufferPointer().cast(), code.GetBufferSize()) }
}

impl Drawing {
    pub(crate) fn new() -> Result<Self> {
        // Without a graphics card, Windows does it on the processor.
        let (device, context) =
            begun(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| begun(D3D_DRIVER_TYPE_WARP))?;

        let (mut corner, mut brightness, mut colour) = (None, None, None);
        let code = compiled(s!("corner"), s!("vs_4_0"))?;
        unsafe { device.CreateVertexShader(bytes(&code), None, Some(&mut corner)) }?;
        let code = compiled(s!("brightness"), s!("ps_4_0"))?;
        unsafe { device.CreatePixelShader(bytes(&code), None, Some(&mut brightness)) }?;
        let code = compiled(s!("colour"), s!("ps_4_0"))?;
        unsafe { device.CreatePixelShader(bytes(&code), None, Some(&mut colour)) }?;

        let mut about = None;
        let described = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<[f32; 8]>() as u32,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        unsafe { device.CreateBuffer(&described, None, Some(&mut about)) }?;
        let mut between = None;
        let described = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ..Default::default()
        };
        unsafe { device.CreateSamplerState(&described, Some(&mut between)) }?;

        // The context is only ever used for this, so these stay.
        let about = made(about)?;
        unsafe {
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&made(corner)?, None);
            context.PSSetSamplers(0, Some(&[between]));
            context.PSSetConstantBuffers(0, Some(&[Some(about.clone())]));
        }
        let (brightness, colour) = (made(brightness)?, made(colour)?);
        Ok(Self { device, context, about, brightness, colour, planes: None })
    }

    /// Draws the first `size` of `texture`, `width` by `height` (both even).
    pub(crate) fn draw(
        &mut self,
        texture: &ID3D11Texture2D,
        size: (u32, u32),
        (width, height): (u32, u32),
    ) -> Result<()> {
        if !self.planes.as_ref().is_some_and(|it| (it.width, it.height) == (width, height)) {
            let plane = |format, width, height| Plane::new(&self.device, format, width, height);
            self.planes = Some(Planes {
                width,
                height,
                brightness: plane(DXGI_FORMAT_R8_UNORM, width, height)?,
                colour: plane(DXGI_FORMAT_R8G8_UNORM, width / 2, height / 2)?,
            });
        }
        let Some(planes) = &self.planes else { return Ok(()) };
        let mut whole = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut whole) };
        let about = [
            size.0 as f32 / whole.Width as f32,
            size.1 as f32 / whole.Height as f32,
            0.25 / width as f32,
            0.25 / height as f32,
            f32::from(u8::from(whole.Format == DXGI_FORMAT_R16G16B16A16_FLOAT)),
            0.,
            0.,
            0.,
        ];
        let mut view = None;
        unsafe { self.device.CreateShaderResourceView(texture, None, Some(&mut view)) }?;
        let context = &self.context;
        unsafe {
            context.UpdateSubresource(&self.about, 0, None, about.as_ptr().cast(), 0, 0);
            context.PSSetShaderResources(0, Some(&[view]));
        }
        planes.brightness.draw(context, &self.brightness);
        planes.colour.draw(context, &self.colour);
        unsafe {
            // Windows wants its texture back.
            context.PSSetShaderResources(0, Some(&[None]));
            context.Flush();
        }
        Ok(())
    }

    /// What was drawn last, if anything was. Waits for the graphics card.
    pub(crate) fn read(&self, since: Instant, seen: impl FnOnce(Picture<'_>)) -> Result<()> {
        let Some(planes) = &self.planes else { return Ok(()) };
        planes.brightness.read(&self.context, |brightness, brightness_row| {
            planes.colour.read(&self.context, |colour, colour_row| {
                let (width, height) = (planes.width, planes.height);
                let took = since.elapsed();
                seen(Picture {
                    width,
                    height,
                    brightness,
                    brightness_row,
                    colour,
                    colour_row,
                    took,
                });
            })
        })?
    }
}

fn begun(with: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    unsafe {
        D3D11CreateDevice(
            None,
            with,
            HMODULE::default(),
            flags,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }?;
    Ok((made(device)?, made(context)?))
}

impl Plane {
    fn new(device: &ID3D11Device, format: DXGI_FORMAT, width: u32, height: u32) -> Result<Self> {
        let drawn = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let here = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..drawn
        };
        let texture = |about| {
            let mut texture = None;
            unsafe { device.CreateTexture2D(about, None, Some(&mut texture)) }?;
            made(texture)
        };
        let (drawn, here) = (texture(&drawn)?, texture(&here)?);
        let mut target = None;
        unsafe { device.CreateRenderTargetView(&drawn, None, Some(&mut target)) }?;
        Ok(Self { drawn, target: made(target)?, here, width, height })
    }

    fn draw(&self, context: &ID3D11DeviceContext, shader: &ID3D11PixelShader) {
        let all = D3D11_VIEWPORT {
            Width: self.width as f32,
            Height: self.height as f32,
            MaxDepth: 1.,
            ..Default::default()
        };
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(self.target.clone())]), None);
            context.RSSetViewports(Some(&[all]));
            context.PSSetShader(shader, None);
            context.Draw(3, 0);
            context.CopyResource(&self.here, &self.drawn);
        }
    }

    fn read<T>(
        &self,
        context: &ID3D11DeviceContext,
        seen: impl FnOnce(&[u8], usize) -> T,
    ) -> Result<T> {
        let mut place = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { context.Map(&self.here, 0, D3D11_MAP_READ, 0, Some(&mut place)) }?;
        let (row, height) = (place.RowPitch as usize, self.height as usize);
        // SAFETY: that many rows, until it's unmapped.
        let bytes = unsafe { std::slice::from_raw_parts(place.pData.cast(), row * height) };
        let seen = seen(bytes, row);
        unsafe { context.Unmap(&self.here, 0) };
        Ok(seen)
    }
}
