//! The messages of a chat on screen (`MessageList.jsx`).

mod day;
mod list;
mod open;
mod row;

pub use list::{Event, MessageList};
pub use open::OpenChat;
pub use row::MessageRow;
