//! The mouse's pointer, which isn't in the pictures X11 gives.

use x11rb::protocol::xfixes::{ConnectionExt as _, CursorNotifyMask, GetCursorImageReply};
use x11rb::protocol::xproto::{ConnectionExt as _, Window};

use super::frames::Part;
use super::{Result, Server};
use crate::nv12::PIXEL;

pub struct Pointer {
    looks: Option<GetCursorImageReply>,
    /// From the picture's upper left corner. None while it isn't over it.
    at: Option<(i32, i32)>,
}

impl Pointer {
    pub fn new(server: &Server) -> Result<Self> {
        server.x.xfixes_query_version(5, 0)?.reply()?;
        server.x.xfixes_select_cursor_input(server.root, CursorNotifyMask::DISPLAY_CURSOR)?;
        Ok(Self { looks: None, at: None })
    }

    /// It has another shape from now on.
    pub fn changes(&mut self) {
        self.looks = None;
    }

    /// Whether it's to be drawn anew. `window`: it's only drawn over that, and what's shared is that; else it's `part` of the
    /// screen.
    pub fn moves(&mut self, server: &Server, window: Option<Window>, part: Part) -> Result<bool> {
        let there = server.x.query_pointer(server.root)?.reply()?;
        let (across, down) = (there.root_x, there.root_y);
        let from = |at: i16, left: i16| i32::from(at) - i32::from(left);
        let at = match window {
            _ if !there.same_screen => None,
            None => Some((from(across, part.x), from(down, part.y))),
            Some(window) if is_over(server, window, there.child)? => {
                let it = server.x.translate_coordinates(server.root, window, across, down)?;
                let it = it.reply()?;
                Some((i32::from(it.dst_x), i32::from(it.dst_y)))
            }
            Some(_) => None,
        };
        let is_new = self.looks.is_none() || at != self.at;
        self.at = at;
        if self.looks.is_none() {
            self.looks = Some(server.x.xfixes_get_cursor_image()?.reply()?);
        }
        Ok(is_new)
    }

    pub fn draw(&self, pixels: &mut [u8], part: Part) {
        let (Some(looks), Some((x, y))) = (&self.looks, self.at) else { return };
        let left = x - i32::from(looks.xhot);
        let top = y - i32::from(looks.yhot);
        let (width, height) = (i32::from(part.width), i32::from(part.height));
        for (place, colour) in looks.cursor_image.iter().enumerate() {
            let across = usize::from(looks.width.max(1));
            let (x, y) = (left + (place % across) as i32, top + (place / across) as i32);
            if !(0..width).contains(&x) || !(0..height).contains(&y) {
                continue;
            }
            let at = y as usize * part.row() + x as usize * PIXEL;
            // Its colours are already as much less as it's see-through.
            let [blue, green, red, solid] = colour.to_le_bytes();
            for (under, over) in pixels[at..at + 3].iter_mut().zip([blue, green, red]) {
                let left = u32::from(*under) * u32::from(255 - solid) / 255;
                *under = (u32::from(over) + left).min(255) as u8;
            }
        }
    }
}

/// Nothing else is between them. `under`: what's under the pointer on the screen itself.
fn is_over(server: &Server, window: Window, mut under: Window) -> Result<bool> {
    while under != x11rb::NONE {
        if under == window {
            return Ok(true);
        }
        under = server.x.query_pointer(under)?.reply()?.child;
    }
    Ok(false)
}
