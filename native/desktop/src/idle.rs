//! For how long nobody has used the computer, whatever window they're in (`electron/idle.js`): while they do, their
//! phones stay quiet.

use std::time::Duration;

use crate::Place;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Idle {
    /// Since anything was last pressed or moved.
    pub since: Duration,
    pub is_locked: bool,
}

/// None where the system can't say: on Wayland, as today's app. `place`: who's asked whether it's locked.
#[cfg(target_os = "linux")]
pub async fn idle(place: &Place) -> Option<Idle> {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|it| !it.is_empty())
        || std::env::var_os("XDG_SESSION_TYPE").is_some_and(|it| it == "wayland");
    if is_wayland {
        return None;
    }
    let (since, is_saving) = linux::screen()?;
    Some(Idle { since, is_locked: is_saving || linux::is_locked(place).await.unwrap_or(false) })
}

#[cfg(windows)]
pub async fn idle(_: &Place) -> Option<Idle> {
    Some(Idle { since: windows::since()?, is_locked: windows::is_locked() })
}

#[cfg(target_os = "linux")]
mod linux {
    use std::time::Duration;

    use x11rb::connection::Connection as _;
    use x11rb::protocol::screensaver::{ConnectionExt as _, State};
    use zbus::{Result, connection::Builder, proxy};

    use crate::Place;

    const ANSWERS_WITHIN: Duration = Duration::from_secs(2);

    /// And whether the screen saver's on.
    pub(super) fn screen() -> Option<(Duration, bool)> {
        let (screen, number) = x11rb::connect(None).ok()?;
        let root = screen.setup().roots.get(number)?.root;
        let said = screen.screensaver_query_info(root).ok()?.reply().ok()?;
        let since = Duration::from_millis(said.ms_since_user_input.into());
        Some((since, State::from(said.state) == State::ON))
    }

    #[proxy(
        interface = "org.freedesktop.login1.Session",
        default_service = "org.freedesktop.login1",
        default_path = "/org/freedesktop/login1/session/auto",
        gen_blocking = false
    )]
    trait Session {
        #[zbus(property)]
        fn locked_hint(&self) -> Result<bool>;
    }

    /// As the desktop tells the system once it has locked the screen.
    pub(super) async fn is_locked(place: &Place) -> Result<bool> {
        let builder = match place {
            Place::Desktop => Builder::system()?,
            Place::Bus(address) => Builder::address(address.as_str())?,
        };
        let connection = builder.method_timeout(ANSWERS_WITHIN).build().await?;
        SessionProxy::new(&connection).await?.locked_hint().await
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::time::Duration;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::StationsAndDesktops::{
        CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW,
        OpenInputDesktop, UOI_NAME,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    pub(super) fn since() -> Option<Duration> {
        let size = size_of::<LASTINPUTINFO>() as u32;
        let mut last = LASTINPUTINFO { cbSize: size, dwTime: 0 };
        // SAFETY: it writes one of them, of the size that it says.
        let is_known = unsafe { GetLastInputInfo(&raw mut last) }.as_bool();
        // SAFETY: it only says what time it is. That begins again every 49 days, for both.
        let now = unsafe { GetTickCount() };
        is_known.then(|| Duration::from_millis(now.wrapping_sub(last.dwTime).into()))
    }

    /// What's typed goes to another desktop than the one that windows are on, or to one that can't be opened.
    pub(super) fn is_locked() -> bool {
        // SAFETY: it's given no memory, and what it opens is closed below.
        let opened =
            unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) };
        let Ok(desktop) = opened else { return true };
        let mut name = [0_u16; 32];
        let (into, size) = (Some(name.as_mut_ptr().cast()), size_of_val(&name) as u32);
        // SAFETY: it writes no more than `size` bytes into `name`, which outlives the call.
        let read =
            unsafe { GetUserObjectInformationW(HANDLE(desktop.0), UOI_NAME, into, size, None) };
        // SAFETY: it was opened above, and nothing uses it any more.
        let _ = unsafe { CloseDesktop(desktop) };
        let length = name.iter().position(|it| *it == 0).unwrap_or(name.len());
        read.is_err() || !String::from_utf16_lossy(&name[..length]).eq_ignore_ascii_case("default")
    }
}
