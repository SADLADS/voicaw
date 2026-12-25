//! Whether the person asked the system for less motion.

use crate::Place;

/// Asks each time, so whoever wants to know asks again when it may have changed. No if the system can't say.
#[cfg(windows)]
#[allow(unsafe_code)]
pub async fn wants_less(_: &Place) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows::core::BOOL;

    let mut moves = BOOL::from(true);
    let into = Some((&raw mut moves).cast());
    let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: it writes one BOOL, which is there until it's back.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, into, none) };
    asked.is_ok() && !moves.as_bool()
}

/// Asks each time, so whoever wants to know asks again when it may have changed. No if the system can't say.
#[cfg(target_os = "linux")]
pub async fn wants_less(place: &Place) -> bool {
    linux::ask(place).await.unwrap_or(false)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::time::Duration;

    use zbus::zvariant::OwnedValue;
    use zbus::{Result, connection::Builder, proxy};

    use crate::Place;

    const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

    #[proxy(
        interface = "org.freedesktop.portal.Settings",
        default_service = "org.freedesktop.portal.Desktop",
        default_path = "/org/freedesktop/portal/desktop",
        gen_blocking = false
    )]
    trait Settings {
        fn read_one(&self, group: &str, name: &str) -> Result<OwnedValue>;
    }

    pub(super) async fn ask(place: &Place) -> Result<bool> {
        let builder = match place {
            Place::Desktop => Builder::session()?,
            Place::Bus(address) => Builder::address(address.as_str())?,
        };
        let connection = builder.method_timeout(ANSWERS_WITHIN).build().await?;
        let settings = SettingsProxy::new(&connection).await?;
        // The one every desktop is to have, then GNOME's own, which others have had for longer.
        if let Ok(less) = settings.read_one("org.freedesktop.appearance", "reduced-motion").await
            && let Ok(less) = u32::try_from(less)
        {
            return Ok(less == 1);
        }
        let moves = settings.read_one("org.gnome.desktop.interface", "enable-animations").await?;
        Ok(!bool::try_from(moves)?)
    }
}
