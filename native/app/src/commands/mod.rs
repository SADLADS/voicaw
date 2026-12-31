//! Bots' commands in the message box: the list that "/" opens, and what's filled in for one. Those for a message or a person are in
//! their menu and on their card.

mod filling;
mod list;

use gpui::{AnyElement, Pixels, SharedString};
use voicaw_client::commands::Bot;

use crate::avatar::avatar;
use crate::known::Known;

pub use filling::{Filling, Told};
pub use list::{CommandList, Picked};

/// What a bot's called, and its picture, `side` across.
fn bot(of: &Bot, side: Pixels, known: &dyn Known) -> (SharedString, AnyElement) {
    let id = of.id.to_string();
    let username = known.username(&id).unwrap_or_else(|| of.name.clone());
    (called(of, known), avatar(of.id, username, known.picture(&id), side))
}

pub fn called(of: &Bot, known: &dyn Known) -> SharedString {
    known.person(&of.id.to_string()).unwrap_or_else(|| of.name.clone()).into()
}
