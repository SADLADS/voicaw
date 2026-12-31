//! Everything of the native app but its window: formats, encryption, storage, requests, state.
//! Nothing here may depend on GPUI, so all of it can be tested without a window.

pub mod account;
pub mod attachment;
pub mod book;
pub mod bots;
pub mod calls;
pub mod chat;
pub mod commands;
pub mod crop;
pub mod dates;
pub mod device;
pub mod directory;
pub mod editor;
pub mod emoji;
pub mod encryption;
pub mod formatted;
pub mod gifs;
pub mod guilds;
pub mod highlight;
pub mod i18n;
pub mod last;
pub mod links;
pub mod member;
pub mod muting;
pub mod outside;
mod page;
pub mod pages;
pub mod permissions;
pub mod problem;
pub mod reading;
pub mod reports;
pub mod search_box;
pub mod segment;
pub mod server;
pub mod settings;
pub mod soundboard;
pub mod sounds;
pub mod spelling;
pub mod streaming;
pub mod suggestions;
mod synced;
pub mod theme;
#[cfg(test)]
#[cfg(target_os = "linux")]
mod throwaway;
pub mod tile_fit;
pub mod voice;
pub mod voice_message;
pub mod volumes;
pub mod watch_party;
pub mod zoom;

pub use voicaw_core::{link_cleaner, post_quantum, search};
