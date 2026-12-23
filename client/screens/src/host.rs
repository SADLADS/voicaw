// What screens use of the app, so there's one of each: its API client (login, retries, the
// desktop and Android apps' own requests), translations, dates, error texts and icons. The
// JavaScript side is src/screens/index.js.

use leptos::prelude::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    pub type Host;
    // Resolves with the answer's data.
    #[wasm_bindgen(method)]
    fn request(this: &Host, method: &str, path: &str) -> js_sys::Promise;
    #[wasm_bindgen(method)]
    fn t(this: &Host, key: &str, values: &js_sys::Object) -> String;
    #[wasm_bindgen(method, js_name = errorText)]
    fn error_text(this: &Host, error: &JsValue, fallback: Option<&str>) -> String;
    #[wasm_bindgen(method, js_name = formatDate)]
    fn format_date(this: &Host, ms: f64) -> String;
    #[wasm_bindgen(method, js_name = formatDateTime)]
    fn format_date_time(this: &Host, ms: f64) -> String;
    #[wasm_bindgen(method)]
    fn icon(this: &Host, name: &str) -> IconData;

    pub type IconData;
    #[wasm_bindgen(method, getter)]
    pub fn width(this: &IconData) -> u32;
    #[wasm_bindgen(method, getter)]
    pub fn height(this: &IconData) -> u32;
    #[wasm_bindgen(method, getter)]
    pub fn path(this: &IconData) -> String;
}

thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });

pub fn set(host: Host) {
    HOST.set(Some(host));
}

fn with<T>(f: impl FnOnce(&Host) -> T) -> T {
    HOST.with_borrow(|host| f(host.as_ref().expect("setHost first")))
}

/// Told when how dates are shown changes.
#[derive(Clone)]
pub struct Dates(pub ArcTrigger);

fn follow_dates() {
    if let Some(Dates(changed)) = use_context::<Dates>() {
        changed.track();
    }
}

/// The string at `key` ("area.key"), as the app's `t`.
pub fn t(key: &str) -> String {
    t_with(key, &[])
}

/// With its `{{placeholders}}` filled in; a `count` picks the plural.
pub fn t_with(key: &str, values: &[(&str, JsValue)]) -> String {
    let object = js_sys::Object::new();
    for (name, value) in values {
        // (Setting a field of a new, plain object can't fail.)
        let _ = js_sys::Reflect::set(&object, &JsValue::from_str(name), value);
    }
    with(|host| host.t(key, &object))
}

/// Unix seconds as a date, redrawn when how dates are shown changes. So with `date_time`.
pub fn date(seconds: f64) -> String {
    follow_dates();
    with(|host| host.format_date(seconds * 1000.0))
}

pub fn date_time(seconds: f64) -> String {
    follow_dates();
    with(|host| host.format_date_time(seconds * 1000.0))
}

/// An error in people's words (utils/errors.js), `fallback` when there's nothing better to say.
pub fn error_text(error: &JsValue, fallback: Option<&str>) -> String {
    with(|host| host.error_text(error, fallback))
}

pub fn icon(name: &str) -> IconData {
    with(|host| host.icon(name))
}

/// A request to the API: the answer's data, or what the API client threw.
pub async fn request(method: &str, path: &str) -> Result<JsValue, JsValue> {
    let answer = with(|host| host.request(method, path));
    JsFuture::from(answer).await
}
