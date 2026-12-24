//! What the app does outside its window: notifications, the tray and keyboard shortcuts.
//!
//! None of it waits on the window's thread: each has a thread of its own and is only told what to do.

pub mod notifications;
