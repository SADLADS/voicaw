//! A window nobody sees: how a thread hears what Windows has to say.

// Calls to Windows with what outlives them.
#![allow(unsafe_code)]

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, WINDOW_EX_STYLE,
    WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, Result};

type Received = extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// It belongs to the thread, which has to `hear`. Not a message-only one: those aren't told when the taskbar
/// starts again.
pub(crate) fn open(class: PCWSTR, name: &str, received: Received) -> Result<HWND> {
    let program = unsafe { GetModuleHandleW(None) }?.into();
    let about = WNDCLASSW {
        lpfnWndProc: Some(received),
        hInstance: program,
        lpszClassName: class,
        ..Default::default()
    };
    // Fails for the second of a kind, which is fine.
    unsafe { RegisterClassW(&about) };
    let (none, name) = (WINDOW_EX_STYLE(0), HSTRING::from(name));
    let program = Some(program);
    unsafe {
        CreateWindowExW(none, class, &name, WS_OVERLAPPED, 0, 0, 0, 0, None, None, program, None)
    }
}

/// Until PostQuitMessage.
pub(crate) fn hear() {
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&message) };
    }
}
