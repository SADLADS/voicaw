//! Files that are being saved (`attachmentSave.js`): they go on wherever somebody goes in the app meanwhile.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, AsyncApp, Global, SharedString};
use tokio::sync::watch;
use voicaw_client::attachment::{Address, Failed, Store, safe_name};

use crate::look::Looks;
use crate::{file_dialog, saved};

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
    let asked = file_dialog::where_to(&file_dialog::downloads(), &safe_name(name), cx);
    tell(&of.url, Some(Status::Asking), cx);
    let of = of.clone();
    cx.spawn(async move |cx| {
        let status = match asked.await {
            Ok(Ok(Some(to))) => match fetch(of.clone(), to.clone(), cx).await {
                Ok(()) => {
                    cx.update(|cx| saved::add(to, cx));
                    None
                }
                Err(_) => Some(Status::Failed),
            },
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

/// How large a file is (`formatBytes.js`).
pub fn in_words(bytes: u64, cx: &App) -> SharedString {
    if bytes < 1024 {
        return cx.t_with("media.size.bytes", &[("size", &bytes.to_string())]);
    }
    let units = [
        "media.size.kilobytes",
        "media.size.megabytes",
        "media.size.gigabytes",
        "media.size.terabytes",
    ];
    let (mut value, mut unit) = (bytes as f64 / 1024., 0);
    while value >= 1024. && unit < units.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    let digits = usize::from(value < 10.);
    // As JavaScript rounds: what's in the middle goes up.
    let scale = if digits == 1 { 10. } else { 1. };
    let size = format!("{:.digits$}", (value * scale).round() / scale);
    cx.t_with(units[unit], &[("size", &size)])
}
