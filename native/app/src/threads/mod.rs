//! Side conversations in a guild's channel (`guild/ThreadPane.jsx` and the others by it): one that's open beside it or in its
//! place, starting one, all there are, and what's under a message that one was started from.

mod dialog;
mod list;
mod pane;
mod start;
mod summary;

pub use dialog::{rename, start};
pub use list::ThreadList;
pub use pane::ThreadPane;
pub use start::ThreadStart;
pub use summary::summary;

use gpui::App;
use voicaw_client::pages::Route;

use crate::pages::Pages;

/// Beside its channel, in the place of another one that's open: going back is to before them.
pub fn open(guild: i64, channel: i64, thread: i64, cx: &mut App) {
    let route = Route::thread(guild, channel, thread, false);
    Pages::of(cx).update(cx, |pages, cx| match pages.now() {
        Some(Route::Guild { thread: Some(_), .. }) => pages.replace(route, cx),
        _ => pages.go(route, cx),
    });
}
