//! The messages of a chat on screen (`MessageList.jsx`).

mod day;
mod list;
mod new_line;
mod open;
mod row;
mod snippet;

pub use list::{Event, MessageList};
pub use open::{OpenChat, Told};
pub use row::MessageRow;
