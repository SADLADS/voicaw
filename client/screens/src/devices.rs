// Settings → Devices: every device logged in to this account (server/sessions.js), and logging
// one, or every other one, out. A device logged out here can't use its login any more and goes
// back to the login page.

use crate::{
    device_name::{describe, Device},
    host::{self, t, t_with},
    ui::{ConfirmDialog, ErrorLine, Icon, Work},
};
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    // As the server sends them.
    type SentSession;
    #[wasm_bindgen(method, getter)]
    fn id(this: &SentSession) -> String;
    #[wasm_bindgen(method, getter)]
    fn user_agent(this: &SentSession) -> Option<String>;
    #[wasm_bindgen(method, getter)]
    fn ip(this: &SentSession) -> Option<String>;
    #[wasm_bindgen(method, getter)]
    fn created_at(this: &SentSession) -> f64;
    #[wasm_bindgen(method, getter)]
    fn last_used_at(this: &SentSession) -> f64;
    #[wasm_bindgen(method, getter)]
    fn current(this: &SentSession) -> JsValue;
    #[wasm_bindgen(method, getter)]
    fn online(this: &SentSession) -> JsValue;
}

#[derive(Clone, PartialEq)]
struct Session {
    id: String,
    user_agent: String,
    ip: String,
    created_at: f64,
    last_used_at: f64,
    current: bool,
    online: bool,
}

fn sessions_in(data: JsValue) -> Vec<Session> {
    let read = |sent: JsValue| {
        let sent: SentSession = sent.unchecked_into();
        Session {
            id: sent.id(),
            user_agent: sent.user_agent().unwrap_or_default(),
            ip: sent.ip().unwrap_or_default(),
            created_at: sent.created_at(),
            last_used_at: sent.last_used_at(),
            current: sent.current().is_truthy(),
            online: sent.online().is_truthy(),
        }
    };
    js_sys::Array::from(&data).iter().map(read).collect()
}

/// The device's name, and its icon.
fn name_and_icon(user_agent: &str) -> (String, &'static str) {
    match describe(user_agent) {
        Device::AndroidApp => (t("settings.devices.androidApp"), "mobile-screen-button"),
        Device::DesktopApp(None) => (t("settings.devices.desktopApp"), "desktop"),
        Device::DesktopApp(Some(system)) => {
            (t_with("settings.devices.desktopAppOn", &[("system", system.into())]), "desktop")
        }
        Device::Browser { name, system, mobile } => {
            let label = match (name, system) {
                (Some(browser), Some(system)) => {
                    t_with("settings.devices.browserOn", &[("browser", browser.into()), ("system", system.into())])
                }
                (Some(one), None) | (None, Some(one)) => one.to_owned(),
                (None, None) => t("settings.devices.unknown"),
            };
            (label, if mobile { "mobile-screen-button" } else { "laptop" })
        }
    }
}

#[component]
fn DeviceRow(session: Session, busy: RwSignal<bool>, on_log_out: Callback<String>) -> impl IntoView {
    let Session { id, user_agent, ip, created_at, last_used_at, current, online } = session;
    let (name, icon) = name_and_icon(&user_agent);
    let seen = move || match (current, online) {
        (true, _) => t("settings.devices.thisDevice"),
        (_, true) => t("settings.devices.onlineNow"),
        _ => t_with("settings.devices.lastActive", &[("time", host::date_time(last_used_at).into())]),
    };
    let logged_in = move || t_with("settings.devices.loggedIn", &[("date", host::date(created_at).into())]);
    view! {
        <li class="device-row" data-current=current.then_some("true")>
            <Icon name=icon class="device-icon" />
            <div class="device-info">
                <div class="device-name">{name}</div>
                <div class="device-details">
                    <span class:device-online=current || online>{seen}</span>
                    {(!ip.is_empty()).then(|| format!(" · {ip}"))}
                    " · "
                    {logged_in}
                </div>
            </div>
            {(!current)
                .then(|| {
                    view! {
                        <button
                            type="button"
                            class="btn btn-sm btn-secondary"
                            disabled=busy
                            on:click=move |_| on_log_out.run(id.clone())
                        >
                            {t("settings.devices.logOut")}
                        </button>
                    }
                })}
        </li>
    }
}

#[component]
pub fn Devices() -> impl IntoView {
    let sessions = RwSignal::new(None::<Vec<Session>>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let confirm_all = RwSignal::new(false);

    // (`try_set` below: the screen may be closed before an answer comes.)
    spawn_local(async move {
        match host::request("get", "/sessions").await {
            Ok(data) => sessions.try_set(Some(sessions_in(data))).map_or((), drop),
            Err(err) => {
                let text = host::error_text(&err, Some(&t("settings.devices.couldntLoad")));
                error.try_set(Some(text)).map_or((), drop)
            }
        }
    });

    let log_out = Callback::new(move |id: String| {
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            let id = String::from(js_sys::encode_uri_component(&id));
            match host::request("delete", &format!("/sessions/{id}")).await {
                Ok(data) => drop(sessions.try_set(Some(sessions_in(data)))),
                Err(err) => {
                    let text = host::error_text(&err, Some(&t("settings.devices.couldntLogOut")));
                    drop(error.try_set(Some(text)));
                }
            }
            busy.try_set(false);
        });
    });
    let log_out_others = Callback::new(move |()| -> Work {
        Box::pin(async move {
            let data = host::request("delete", "/sessions").await?;
            sessions.try_set(Some(sessions_in(data)));
            Ok(())
        })
    });

    let others = Memo::new(move |_| sessions.with(|all| all.iter().flatten().filter(|s| !s.current).count()));

    view! {
        <div class="settings-card">
            <h5>{t("settings.devices.title")}</h5>
            <p class="admin-setting-help">{t("settings.devices.help")}</p>
            <Show when=move || sessions.with(Option::is_none) && error.with(Option::is_none)>
                <p class="admin-setting-help">{t("common.loading")}</p>
            </Show>
            <Show when=move || sessions.with(Option::is_some)>
                <ul class="device-list">
                    // (Keyed by the whole session: a row is drawn again when any of it changes.)
                    <For
                        each=move || sessions.get().unwrap_or_default()
                        key=|s| (s.id.clone(), s.user_agent.clone(), s.ip.clone(), s.last_used_at.to_bits(), s.current, s.online)
                        let:session
                    >
                        <DeviceRow session=session busy=busy on_log_out=log_out />
                    </For>
                </ul>
            </Show>
            <Show when=move || { others.get() > 0 }>
                <button type="button" class="btn btn-sm btn-danger" disabled=busy on:click=move |_| confirm_all.set(true)>
                    {t("settings.devices.logOutOthers")}
                </button>
            </Show>
            <ErrorLine error=error />
            <Show when=move || confirm_all.get()>
                <ConfirmDialog
                    title=t("settings.devices.logOutOthersTitle")
                    message=t_with("settings.devices.logOutOthersMessage", &[("count", others.get_untracked().into())])
                    confirm_label=t("settings.devices.logOut")
                    on_confirm=log_out_others
                    on_close=move |()| confirm_all.set(false)
                />
            </Show>
        </div>
    }
}
