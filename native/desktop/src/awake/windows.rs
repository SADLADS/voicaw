//! `powercfg /requests` lists it.

// The text it points at outlives each call, and the handle's our own.
#![allow(unsafe_code)]

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::{
    PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired, PowerSetRequest,
};
use windows::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::core::{HSTRING, PWSTR, Result};

use crate::Place;

/// Closing it takes back what it asked for.
pub(super) type Kept = Option<OwnedHandle>;

pub(super) fn keep(_: String, _: Place, why: String) -> Kept {
    ask(&HSTRING::from(why)).ok()
}

fn ask(why: &HSTRING) -> Result<OwnedHandle> {
    let about = REASON_CONTEXT {
        Version: POWER_REQUEST_CONTEXT_VERSION,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        // It's only read, and copied.
        Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(why.as_ptr().cast_mut()) },
    };
    let request = unsafe { OwnedHandle::from_raw_handle(PowerCreateRequest(&about)?.0) };
    for what in [PowerRequestDisplayRequired, PowerRequestSystemRequired] {
        unsafe { PowerSetRequest(HANDLE(request.as_raw_handle()), what) }?;
    }
    Ok(request)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn windows_takes_it() {
        ask(&HSTRING::from("Only a test")).unwrap();
    }
}
