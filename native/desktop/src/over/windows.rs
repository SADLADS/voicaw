// Calls to Windows about a window of ours.
#![allow(unsafe_code)]

use std::io;

use windows::Win32::{
    Foundation::{COLORREF, HWND},
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, HWND_TOPMOST, LWA_ALPHA,
        SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SetForegroundWindow,
        SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_CAPTION,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_POPUP,
    },
};

use super::{Place, SystemWindow, Touch};

pub(super) struct Over {
    window: HWND,
    /// Who had the keyboard.
    before: Option<HWND>,
}

impl Over {
    pub(super) fn show(window: SystemWindow, touch: Touch, place: Place) -> io::Result<Self> {
        let SystemWindow::Windows(window) = window;
        let window = HWND(window as _);
        let mut over = Self { window, before: None };
        let (style, more) = unsafe {
            (GetWindowLongPtrW(window, GWL_STYLE), GetWindowLongPtrW(window, GWL_EXSTYLE))
        };
        // Without an edge or a title bar, which every window gets that doesn't say it's a popup.
        let style = style & !(WS_CAPTION.0 as isize) | WS_POPUP.0 as isize;
        unsafe { SetWindowLongPtrW(window, GWL_STYLE, style) };
        if touch == Touch::Through {
            let through = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
            unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, more | through.0 as isize) };
            // A layered window isn't shown before it's said how.
            unsafe { SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA) }?;
        }
        // Twice: the first can take it to a screen with another scale, and the window then changes its size.
        over.place(place)?;
        over.place(place)?;
        // Says whether it was shown before.
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        if touch == Touch::Takes {
            over.before = Some(unsafe { GetForegroundWindow() });
            // Windows lets who was just asked for by a key.
            let _ = unsafe { SetForegroundWindow(window) };
        }
        Ok(over)
    }

    pub(super) fn place(&self, place: Place) -> io::Result<()> {
        let size = |size: u32| i32::try_from(size).unwrap_or(i32::MAX);
        let (width, height) = (size(place.width), size(place.height));
        let flags = SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let above = Some(HWND_TOPMOST);
        unsafe { SetWindowPos(self.window, above, place.left, place.top, width, height, flags) }?;
        Ok(())
    }
}

impl Drop for Over {
    fn drop(&mut self) {
        let Some(before) = self.before else { return };
        // Only the one that has it may give it away.
        if unsafe { GetForegroundWindow() } == self.window {
            let _ = unsafe { SetForegroundWindow(before) };
        }
    }
}
