//! What a screen or a window looks like now.

// Memory that's shared with the server.
#![allow(unsafe_code)]

use std::os::fd::OwnedFd;
use std::ptr::null_mut;

use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::shm::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ConnectionExt as _, Drawable, ImageFormat, ImageOrder, Window};
use x11rb::rust_connection::RustConnection;

use super::{Result, Server};
use crate::Error;
use crate::nv12::PIXEL;

/// Part of something that's drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub of: Drawable,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

impl Part {
    fn bytes(self) -> usize {
        usize::from(self.width) * usize::from(self.height) * PIXEL
    }

    pub fn size(self) -> (u32, u32) {
        (u32::from(self.width), u32::from(self.height))
    }

    /// Of a picture of it.
    pub fn row(self) -> usize {
        usize::from(self.width) * PIXEL
    }
}

impl Server {
    /// The monitor of that name.
    pub fn screen(&self, name: isize) -> Result<Part> {
        let screens = self.screens()?;
        let it = screens.iter().find(|it| it.name as isize == name).ok_or(Error::Gone)?;
        Ok(Part { of: self.root, x: it.x, y: it.y, width: it.width, height: it.height })
    }

    /// Its own picture as it is now, in a pixmap that's to be freed. None while it isn't shown.
    pub fn of_window(&self, window: Window) -> Result<Option<Part>> {
        let x = &self.x;
        let pixmap = x.generate_id()?;
        if x.composite_name_window_pixmap(window, pixmap)?.check().is_err() {
            x.get_geometry(window)?.reply().map_err(|_| Error::Gone)?;
            return Ok(None);
        }
        let it = x.get_geometry(pixmap)?.reply()?;
        // It has the window's border round it, which only old programs have.
        let border = x.get_geometry(window)?.reply().map_err(|_| Error::Gone)?.border_width;
        let inside = |length: u16| length.saturating_sub(2 * border).max(1);
        let (x, y) = (border as i16, border as i16);
        let (width, height) = (inside(it.width), inside(it.height));
        Ok(Some(Part { of: pixmap, x, y, width, height }))
    }
}

/// Room for one, which the server writes into.
struct Shared {
    known_as: shm::Seg,
    from: *mut u8,
    length: usize,
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: it's what was mapped, and nothing borrows it any more.
        let _ = unsafe { munmap(self.from.cast(), self.length) };
    }
}

impl Shared {
    fn new(x: &RustConnection, length: usize) -> Result<Self> {
        let why = |error: rustix::io::Errno| Error::Other(error.to_string());
        let file: OwnedFd = memfd_create("voicaw-screen", MemfdFlags::CLOEXEC).map_err(why)?;
        ftruncate(&file, length as u64).map_err(why)?;
        let how = (ProtFlags::READ | ProtFlags::WRITE, MapFlags::SHARED);
        // SAFETY: a new place, of a file that's as long.
        let from = unsafe { mmap(null_mut(), length, how.0, how.1, &file, 0) }.map_err(why)?;
        let known_as = x.generate_id()?;
        let shared = Self { known_as, from: from.cast(), length };
        x.shm_attach_fd(known_as, file, false)?.check()?;
        Ok(shared)
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: it's ours for as long, and the server only writes when it's asked to, which is waited for.
        unsafe { std::slice::from_raw_parts_mut(self.from, self.length) }
    }
}

pub struct Frames {
    shared: Option<Shared>,
    /// The server is on another computer, or can't.
    is_apart: bool,
    /// What came by itself, then.
    sent: Vec<u8>,
}

impl Frames {
    pub fn new(server: &Server) -> Result<Self> {
        let setup = server.x.setup();
        let is_ours = setup.image_byte_order == ImageOrder::LSB_FIRST;
        let is_shared = server.x.extension_information(shm::X11_EXTENSION_NAME)?.is_some()
            && server
                .x
                .shm_query_version()?
                .reply()
                .is_ok_and(|it| (it.major_version, it.minor_version) >= (1, 2));
        if !is_ours {
            return Err(Error::Other("the server's numbers are the other way round".into()));
        }
        Ok(Self { shared: None, is_apart: !is_shared, sent: Vec::new() })
    }

    /// All of `part` has to be there. Rows of `Part::row` bytes.
    pub fn take(&mut self, server: &Server, part: Part) -> Result<&mut [u8]> {
        let (x, length) = (&server.x, part.bytes());
        if !self.is_apart && self.shared.as_ref().is_none_or(|it| it.length < length) {
            if let Some(old) = self.shared.take() {
                x.shm_detach(old.known_as)?;
            }
            match Shared::new(x, length) {
                Ok(shared) => self.shared = Some(shared),
                Err(_) => self.is_apart = true,
            }
        }
        let Part { of, x: left, y: top, width, height } = part;
        let all = u32::MAX;
        let depth = if let Some(shared) = &self.shared {
            let how = u8::from(ImageFormat::Z_PIXMAP);
            let to = shared.known_as;
            x.shm_get_image(of, left, top, width, height, all, how, to, 0)?.reply()?.depth
        } else {
            let how = ImageFormat::Z_PIXMAP;
            let it = x.get_image(how, of, left, top, width, height, all)?.reply()?;
            self.sent = it.data;
            it.depth
        };
        let formats = &x.setup().pixmap_formats;
        let is_known = |it: &&x11rb::protocol::xproto::Format| it.depth == depth;
        let bits = formats.iter().find(is_known).map(|it| it.bits_per_pixel);
        // Eight bits for each colour, in the order that all have them in who have as many.
        if !matches!(depth, 24 | 32) || bits != Some(32) {
            return Err(Error::Other(format!("{depth} bits for each pixel")));
        }
        let bytes = match &mut self.shared {
            Some(shared) => shared.bytes(),
            None => &mut self.sent[..],
        };
        bytes.get_mut(..length).ok_or_else(|| Error::Other("part of a picture".into()))
    }
}
