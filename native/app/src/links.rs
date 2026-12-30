//! Links that are pasted lose their tracking, if that's what's chosen (Settings, Privacy).

use std::path::Path;

use gpui::{App, AppContext, Global};
use voicaw_client::links::LinkRules;

use crate::clock::now;
use crate::look::Looks;
use crate::session::Sessions;

#[derive(Default)]
struct Links(LinkRules);
impl Global for Links {}

/// The app's starting. `folder`: where it keeps what's its own.
pub fn start(folder: &Path, cx: &mut App) {
    cx.set_global(Links(LinkRules::new(folder)));
}

/// `text` as it's pasted. Newer rules are asked for meanwhile, for the next time.
pub fn cleaned(text: &str, cx: &mut App) -> String {
    if !cx.settings().privacy.clean_links {
        return text.to_owned();
    }
    let rules = cx.default_global::<Links>().0.clone();
    if let Some(server) = Sessions::of(cx).read(cx).server().cloned() {
        let rules = rules.clone();
        cx.background_spawn(async move { rules.refresh(&server, now()).await }).detach();
    }
    rules.clean(text)
}
