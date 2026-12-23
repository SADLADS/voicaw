// Voicaw's screens in Rust, with Leptos (see Rust screens in docs/client.md). React still draws
// the app: components/RustScreen.jsx gives a screen an element to draw in, and src/screens/ lends
// it the app's own API client, translations, dates, errors and icons (host.rs).

mod device_name;
mod devices;
mod host;
mod ui;

use leptos::prelude::*;
use std::any::Any;
use wasm_bindgen::prelude::*;

/// What screens use of the app, given once before any is shown (src/screens/index.js).
#[wasm_bindgen(js_name = setHost)]
pub fn set_host(host: host::Host) {
    // A panic stops the WebAssembly with only "unreachable": say what it was.
    std::panic::set_hook(Box::new(|info| leptos::logging::error!("{info}")));
    host::set(host);
}

/// A screen being shown; freeing it takes it off the page.
#[wasm_bindgen]
pub struct Screen {
    _mounted: Box<dyn Any>,
    dates: ArcTrigger,
}

#[wasm_bindgen]
impl Screen {
    /// Draws dates again: how they're shown has changed (Settings → Date & time).
    #[wasm_bindgen(js_name = datesChanged)]
    pub fn dates_changed(&self) {
        self.dates.notify();
    }
}

/// Settings → Devices.
#[wasm_bindgen(js_name = showDevices)]
pub fn show_devices(element: web_sys::HtmlElement) -> Screen {
    let dates = ArcTrigger::new();
    let shown = dates.clone();
    let mounted = leptos::mount::mount_to(element, move || {
        provide_context(host::Dates(shown));
        view! { <devices::Devices /> }
    });
    Screen { _mounted: Box::new(mounted), dates }
}
