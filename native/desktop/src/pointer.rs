//! The mouse's pointer.

/// Until it's moved: then the window that it's over says again how it looks. From the window's own thread.
#[allow(unsafe_code)]
pub fn hide() {
    use windows::Win32::UI::WindowsAndMessaging::SetCursor;

    // SAFETY: it takes none for no pointer, and what it was isn't ours to free.
    unsafe { SetCursor(None) };
}
