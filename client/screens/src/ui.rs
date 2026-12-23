// Pieces screens share, the same as the React ones (components/Icon.jsx, guild/Modal.jsx,
// guild/ConfirmDialog.jsx), so the app's CSS fits both.

use crate::host::{self, t};
use leptos::{ev, html, portal::Portal, prelude::*, task::spawn_local};
use std::{future::Future, pin::Pin};
use wasm_bindgen::JsValue;

/// One of src/screens/index.js's icons.
#[component]
pub fn Icon(name: &'static str, #[prop(default = "")] class: &'static str) -> impl IntoView {
    let icon = host::icon(name);
    view! {
        <svg
            class=format!("svg-inline--fa fa-{name} fa-fw {class}")
            role="img"
            viewBox=format!("0 0 {} {}", icon.width(), icon.height())
            aria-hidden="true"
        >
            <path fill="currentColor" d=icon.path() />
        </svg>
    }
}

/// A dialog over everything. Closes on Escape (unless something open over it already handled
/// it) or a click on the backdrop.
#[component]
pub fn Modal(
    title: String,
    #[prop(into)] on_close: Callback<()>,
    children: ChildrenFn,
    #[prop(into)] actions: ViewFn,
) -> impl IntoView {
    let escape = window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" && !event.default_prevented() {
            on_close.run(());
        }
    });
    on_cleanup(move || escape.remove());
    let children = StoredValue::new(children);
    let actions = StoredValue::new(actions);
    view! {
        <Portal>
            <div
                class="vc-dialog-backdrop"
                on:mousedown=move |event| {
                    if event.target() == event.current_target() {
                        on_close.run(());
                    }
                }
            >
                <div class="vc-dialog" role="dialog" aria-modal="true" aria-label=title.clone()>
                    <div class="vc-dialog-header">
                        <h5>{title.clone()}</h5>
                        <button type="button" class="vc-dialog-close" aria-label=t("common.close") on:click=move |_| on_close.run(())>
                            "×"
                        </button>
                    </div>
                    <div class="vc-dialog-body">{move || children.with_value(|draw| draw())}</div>
                    <div class="vc-dialog-actions">{move || actions.with_value(ViewFn::run)}</div>
                </div>
            </div>
        </Portal>
    }
}

pub type Work = Pin<Box<dyn Future<Output = Result<(), JsValue>>>>;

/// "Are you sure?": `on_confirm` runs on the red button, which starts focused, so Enter confirms;
/// its error is shown here.
#[component]
pub fn ConfirmDialog(
    title: String,
    message: String,
    confirm_label: String,
    #[prop(into)] on_confirm: Callback<(), Work>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let button = NodeRef::<html::Button>::new();
    Effect::new(move || {
        if let Some(button) = button.get() {
            // (Nothing to do if it can't be focused.)
            let _ = button.focus();
        }
    });
    let confirm = move |_| {
        busy.set(true);
        error.set(None);
        let work = on_confirm.run(());
        spawn_local(async move {
            match work.await {
                Ok(()) => {
                    // (`try_`: the dialog may be gone by now.)
                    on_close.try_run(());
                }
                Err(err) => {
                    error.try_set(Some(host::error_text(&err, None)));
                    busy.try_set(false);
                }
            }
        });
    };
    view! {
        <Modal
            title=title
            on_close=on_close
            actions=move || {
                view! {
                    <button type="button" class="btn btn-secondary btn-sm" on:click=move |_| on_close.run(())>
                        {t("common.cancel")}
                    </button>
                    <button type="button" class="btn btn-danger btn-sm" node_ref=button disabled=busy on:click=confirm>
                        {confirm_label.clone()}
                    </button>
                }
            }
        >
            <p>{message.clone()}</p>
            <ErrorLine error=error />
        </Modal>
    }
}

/// An error under what failed.
#[component]
pub fn ErrorLine(error: RwSignal<Option<String>>) -> impl IntoView {
    move || error.get().map(|text| view! { <p class="error-msg" role="alert">{text}</p> })
}
