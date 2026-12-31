//! The one way to every site but the server.

use std::sync::OnceLock;

use voicaw_client::outside::Outside;

/// None if the system has no certificates. The first time it reads them, so not on the window's thread.
pub fn outside() -> Option<&'static Outside> {
    static OUTSIDE: OnceLock<Option<Outside>> = OnceLock::new();
    OUTSIDE.get_or_init(made).as_ref()
}

fn made() -> Option<Outside> {
    // Only for the compare scripts, whose media server is on this computer. No program we give anybody has it.
    #[cfg(feature = "drive")]
    if std::env::var_os("VOICAW_DRIVE_OUTSIDE").is_some() {
        return Outside::open_to_this_computer();
    }
    Outside::new()
}
