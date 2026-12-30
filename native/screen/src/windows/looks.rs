//! What each looks like in a list to choose from. By GDI: a real sharing of each for a moment would draw a border round them all.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, GetMonitorInfoW, HALFTONE, HBITMAP,
    HDC, HGDIOBJ, HMONITOR, MONITORINFO, ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode,
    StretchBlt,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    DI_FLAGS, DI_MASK, DI_NORMAL, DrawIconEx, GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW,
    GetWindowRect, HICON, ICON_BIG, ICON_SMALL2, IsHungAppWindow, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_GETICON,
};

use crate::{ICON, Id, LOOK, Look, Small, small};

const PIXEL: usize = 4;
/// `PW_RENDERFULLCONTENT`: what the graphics card has drawn too.
const ALL_OF_IT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
/// In milliseconds, for a window to say which icon it has.
const PATIENCE: u32 = 50;

/// Of each of these, in the same order. Takes a while for many.
pub fn looks(ids: &[Id]) -> Vec<Look> {
    // One that's gone meanwhile has neither.
    let look = |id: &Id| match *id {
        Id::Screen(screen) => {
            Look { picture: screen_picture(HMONITOR(screen as *mut _)), icon: None }
        }
        Id::Window(window) => {
            let window = HWND(window as *mut _);
            // It wouldn't answer.
            if unsafe { IsHungAppWindow(window) }.as_bool() {
                return Look::default();
            }
            Look { picture: window_picture(window), icon: icon(window) }
        }
    };
    ids.iter().map(look).collect()
}

/// Something to draw on.
struct Canvas {
    on: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u8,
    size: (u32, u32),
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.on, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.on);
        }
    }
}

impl Canvas {
    /// Empty, and see-through.
    fn new(size: (u32, u32)) -> Option<Self> {
        let about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0 as i32,
                // Rows from the top.
                biHeight: -(size.1 as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels: *mut c_void = std::ptr::null_mut();
        unsafe {
            let bitmap =
                CreateDIBSection(None, &about, DIB_RGB_COLORS, &mut pixels, None, 0).ok()?;
            let on = CreateCompatibleDC(None);
            let before = SelectObject(on, bitmap.into());
            Some(Self { on, bitmap, before, pixels: pixels.cast(), size })
        }
    }

    fn pixels(&self) -> Vec<u8> {
        let length = self.size.0 as usize * self.size.1 as usize * PIXEL;
        // SAFETY: that many are there for as long as the bitmap, and nothing's still being drawn.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.pixels, length).to_vec()
        }
    }

    /// Part of something else, made as large as this.
    fn take(&self, from: HDC, part: RECT) -> Option<()> {
        let (width, height) = (part.right - part.left, part.bottom - part.top);
        let (to_width, to_height) = (self.size.0 as i32, self.size.1 as i32);
        let how = SRCCOPY | CAPTUREBLT;
        unsafe {
            SetStretchBltMode(self.on, HALFTONE);
            let (x, y) = (part.left, part.top);
            StretchBlt(self.on, 0, 0, to_width, to_height, Some(from), x, y, width, height, how)
        }
        .as_bool()
        .then_some(())
    }

    /// There's nothing to be seen through it.
    fn solid(&self) -> Small {
        let mut pixels = self.pixels();
        for pixel in pixels.as_chunks_mut::<PIXEL>().0 {
            pixel[3] = 255;
        }
        Small { width: self.size.0, height: self.size.1, pixels }
    }
}

fn size(part: RECT) -> Option<(u32, u32)> {
    let length = |from: i32, to: i32| u32::try_from(to - from).ok().filter(|it| *it > 0);
    Some((length(part.left, part.right)?, length(part.top, part.bottom)?))
}

fn screen_picture(screen: HMONITOR) -> Option<Small> {
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(screen, &mut about) }.as_bool() {
        return None;
    }
    let canvas = Canvas::new(small(size(about.rcMonitor)?, LOOK))?;
    let all = unsafe { GetDC(None) };
    let taken = canvas.take(all, about.rcMonitor);
    unsafe { ReleaseDC(None, all) };
    taken.map(|()| canvas.solid())
}

fn window_picture(window: HWND) -> Option<Small> {
    let mut place = RECT::default();
    unsafe { GetWindowRect(window, &mut place) }.ok()?;
    let whole = size(place)?;
    let drawn = Canvas::new(whole)?;
    if !unsafe { PrintWindow(window, drawn.on, ALL_OF_IT) }.as_bool() {
        return None;
    }
    let canvas = Canvas::new(small(whole, LOOK))?;
    canvas
        .take(drawn.on, RECT { left: 0, top: 0, right: whole.0 as i32, bottom: whole.1 as i32 })?;
    Some(canvas.solid())
}

fn icon(window: HWND) -> Option<Small> {
    let said = |which: u32| {
        let mut icon = 0;
        let (which, how) = (WPARAM(which as usize), SMTO_ABORTIFHUNG);
        let icon_to = Some(&raw mut icon);
        unsafe {
            SendMessageTimeoutW(window, WM_GETICON, which, LPARAM(0), how, PATIENCE, icon_to)
        };
        icon
    };
    let icon = [ICON_BIG, ICON_SMALL2].into_iter().map(said).find(|it| *it != 0).or_else(|| {
        let all = [GCLP_HICON, GCLP_HICONSM].into_iter();
        all.map(|which| unsafe { GetClassLongPtrW(window, which) }).find(|it| *it != 0)
    })?;
    let icon = HICON(icon as *mut _);
    let mut pixels = drawn(icon, DI_NORMAL)?;
    let is_old = pixels.as_chunks::<PIXEL>().0.iter().all(|pixel| pixel[3] == 0);
    if is_old {
        // From before they said how solid each pixel is: what's black in its mask is there.
        let mask = drawn(icon, DI_MASK)?;
        let both = pixels.as_chunks_mut::<PIXEL>().0.iter_mut().zip(mask.as_chunks::<PIXEL>().0);
        for (pixel, mask) in both {
            pixel[3] = if mask[0] == 0 { 255 } else { 0 };
        }
    } else {
        for [blue, green, red, solid] in pixels.as_chunks_mut::<PIXEL>().0 {
            // It was drawn over nothing, which made it as much darker.
            let whole = u32::from(*solid).max(1);
            let was = |it: u8| (u32::from(it) * 255 / whole).min(255) as u8;
            (*blue, *green, *red) = (was(*blue), was(*green), was(*red));
        }
    }
    Some(Small { width: ICON.0, height: ICON.1, pixels })
}

fn drawn(icon: HICON, how: DI_FLAGS) -> Option<Vec<u8>> {
    let canvas = Canvas::new(ICON)?;
    let (width, height) = (ICON.0 as i32, ICON.1 as i32);
    unsafe { DrawIconEx(canvas.on, 0, 0, icon, width, height, 0, None, how) }.ok()?;
    Some(canvas.pixels())
}
