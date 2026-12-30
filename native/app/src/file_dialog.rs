//! The system's dialogs that ask which file, or where to. Windows has its own words for what they're for; on Linux
//! they're said here.

use std::path::{Path, PathBuf};

use futures::channel::oneshot::Receiver;
use gpui::{App, PathPromptOptions};

#[cfg(target_os = "linux")]
fn say(cx: &App) {
    use crate::look::Looks;

    let (open, save) = (cx.t("chat.composer.uploadFile"), cx.t("common.save"));
    gpui_platform_linux::set_dialog_titles(open.into(), save.into());
}

#[cfg(windows)]
fn say(_: &App) {}

/// None if they'd rather not. Fails if there's nothing that asks.
pub fn which(several: bool, cx: &App) -> Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    say(cx);
    let wanted =
        PathPromptOptions { files: true, directories: false, multiple: several, prompt: None };
    cx.prompt_for_paths(wanted)
}

/// Likewise. `name`: what it would be called.
pub fn where_to(folder: &Path, name: &str, cx: &App) -> Receiver<anyhow::Result<Option<PathBuf>>> {
    say(cx);
    cx.prompt_for_new_path(folder, Some(name))
}

/// Where a browser puts what's saved.
pub fn downloads() -> PathBuf {
    dirs::download_dir().or_else(dirs::home_dir).unwrap_or_default()
}
