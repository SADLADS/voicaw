//! Files that are being saved (`attachmentSave.js`): they go on wherever somebody goes in the app meanwhile.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, AsyncApp, Global};
use tokio::sync::watch;
use voicaw_client::attachment::{Address, Failed, Store, safe_name};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    /// They're asked where to.
    Asking,
    /// How much of it is here, from 0 to 1.
    Coming(f32),
    /// Until it's tried again.
    Failed,
}

/// By where the files are.
#[derive(Default)]
pub struct Downloads(HashMap<String, Status>);

impl Global for Downloads {}

/// None: nothing's happening.
pub fn status(of: &Address, cx: &App) -> Option<Status> {
    cx.try_global::<Downloads>()?.0.get(&of.url).copied()
}

fn set(url: &str, status: Option<Status>, cx: &mut AsyncApp) {
    cx.update(|cx| tell(url, status, cx));
}

fn tell(url: &str, status: Option<Status>, cx: &mut App) {
    let all = &mut cx.default_global::<Downloads>().0;
    match status {
        Some(status) => all.insert(url.to_owned(), status),
        None => all.remove(url),
    };
}

/// Asks where to, then saves it there. Nothing if that's going on already.
pub fn save(of: &Arc<Address>, name: &str, cx: &mut App) {
    if matches!(status(of, cx), Some(Status::Asking | Status::Coming(_))) {
        return;
    }
    let folder = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_default();
    let asked = cx.prompt_for_new_path(&folder, Some(&safe_name(name)));
    tell(&of.url, Some(Status::Asking), cx);
    let of = of.clone();
    cx.spawn(async move |cx| {
        let status = match asked.await {
            Ok(Ok(Some(to))) => fetch(of.clone(), to, cx).await.err().map(|_| Status::Failed),
            Ok(Ok(None)) | Err(_) => None,
            Ok(Err(_)) => Some(Status::Failed),
        };
        set(&of.url, status, cx);
    })
    .detach();
}

async fn fetch(of: Arc<Address>, to: PathBuf, cx: &mut AsyncApp) -> Result<(), Failed> {
    set(&of.url, Some(Status::Coming(0.)), cx);
    let (told, mut hears) = watch::channel(0.);
    let from = of.clone();
    let saving = cx
        .background_executor()
        .spawn(async move { Store::get().ok_or(Failed::Network)?.save(from, to, told).await });
    while hears.changed().await.is_ok() {
        let now = *hears.borrow_and_update();
        set(&of.url, Some(Status::Coming(now)), cx);
    }
    saving.await
}
