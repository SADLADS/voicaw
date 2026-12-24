//! What there is to share.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use windows::Graphics::Capture::GraphicsCaptureItem;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, MONITORINFOF_PRIMARY,
    WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, factory};

use crate::Error;

/// Good for as long as it's there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Screen(isize),
    Window(isize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: Id,
    /// A window's title. Screens have none: they're told apart by their place in the list.
    pub name: String,
    /// Whose it is, for sharing its sound as well. 0 for a screen.
    pub process: u32,
}

/// Screens, the main one first, then windows, the ones in front first. Not this program's own.
pub fn sources() -> Vec<Source> {
    let mut screens: Vec<HMONITOR> = Vec::new();
    let mut windows: Vec<HWND> = Vec::new();
    // They only fail when told to stop, and are never.
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(each_screen), LPARAM(&raw mut screens as isize))
    };
    let _ = unsafe { EnumWindows(Some(each_window), LPARAM(&raw mut windows as isize)) };
    screens.sort_by_key(|screen| !is_main(*screen));
    let screens = screens.into_iter().map(|screen| Source {
        id: Id::Screen(screen.0 as isize),
        name: String::new(),
        process: 0,
    });
    screens.chain(windows.into_iter().filter_map(window)).collect()
}

extern "system" fn each_screen(screen: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
    // SAFETY: `sources` gives its own list, and waits.
    unsafe { &mut *(all.0 as *mut Vec<HMONITOR>) }.push(screen);
    true.into()
}

extern "system" fn each_window(window: HWND, all: LPARAM) -> BOOL {
    // SAFETY: as above.
    unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(window);
    true.into()
}

fn is_main(screen: HMONITOR) -> bool {
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(screen, &mut about) }.as_bool()
        && about.dwFlags & MONITORINFOF_PRIMARY != 0
}

/// Only if it's one a person would call a window.
fn window(window: HWND) -> Option<Source> {
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    let shown = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    if !shown || style & WS_EX_TOOLWINDOW.0 != 0 {
        return None;
    }
    // Hidden in ways that count as shown: on another desktop, or an app that's only been kept ready.
    let mut cloaked = 0u32;
    let size = size_of::<u32>() as u32;
    let asked =
        unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size) };
    if asked.is_ok() && cloaked != 0 {
        return None;
    }
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    if process == std::process::id() {
        return None;
    }
    let mut name = vec![0; unsafe { GetWindowTextLengthW(window) } as usize + 1];
    let length = unsafe { GetWindowTextW(window, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..length]);
    (!name.trim().is_empty()).then_some(Source { id: Id::Window(window.0 as isize), name, process })
}

impl Id {
    pub(crate) fn is_there(self) -> bool {
        let mut about =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        match self {
            Self::Screen(id) => unsafe { GetMonitorInfoW(HMONITOR(id as *mut _), &mut about) },
            Self::Window(id) => unsafe { IsWindow(Some(HWND(id as *mut _))) },
        }
        .as_bool()
    }

    pub(crate) fn item(self) -> Result<GraphicsCaptureItem, Error> {
        let make = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item = match self {
            Self::Screen(id) => unsafe { make.CreateForMonitor(HMONITOR(id as *mut _)) },
            Self::Window(id) => unsafe { make.CreateForWindow(HWND(id as *mut _)) },
        };
        item.map_err(|_| Error::Gone)
    }
}
