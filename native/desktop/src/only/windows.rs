//! An event with a name made from the app's folder.

// Calls to Windows with handles that are ours and kept.
#![allow(unsafe_code)]

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{HSTRING, Owned};

pub(super) struct Calls(Arc<Event>);

struct Event(Owned<HANDLE>);

// SAFETY: an event is made to be used by several threads.
unsafe impl Send for Event {}
// SAFETY: as above.
unsafe impl Sync for Event {}

fn name(folder: &Path) -> HSTRING {
    // A backslash would mean something else.
    format!(r"Local\voicaw {}", folder.display().to_string().replace('\\', "/")).into()
}

impl Calls {
    pub(super) fn new(folder: &Path) -> io::Result<Self> {
        // Each time it's set, one wait ends.
        let event = unsafe { CreateEventW(None, false, false, &name(folder)) }?;
        Ok(Self(Arc::new(Event(unsafe { Owned::new(event) }))))
    }

    pub(super) fn listen(
        &self,
        asked: Arc<dyn Fn(Option<String>) + Send + Sync>,
    ) -> io::Result<()> {
        let event = self.0.clone();
        let listen = move || {
            while unsafe { WaitForSingleObject(*event.0, INFINITE) } == WAIT_OBJECT_0 {
                asked(None);
            }
        };
        thread::Builder::new().name("asked to open".into()).spawn(listen)?;
        Ok(())
    }
}

pub(super) fn ask(folder: &Path) -> io::Result<()> {
    let event = unsafe { Owned::new(OpenEventW(EVENT_MODIFY_STATE, false, &name(folder))?) };
    // This one was just started by the person, so it may say who comes to the front.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    unsafe { SetEvent(*event) }?;
    Ok(())
}
