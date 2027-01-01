//! The messages of a chat on screen (`MessageList.jsx`).

mod alone;
mod day;
mod edit;
mod list;
mod new_line;
mod notice;
mod open;
mod parts;
mod poll;
mod reacted;
pub(crate) mod reactions;
mod reading;
mod row;
mod snippet;
mod tools;
mod versions;
mod voters;

pub use alone::MessageAlone;
pub use edit::{Edit, Edited};
pub use list::{Event, MessageList};
pub use open::{OpenChat, Told};
pub(crate) use parts::{offered, spins};
pub use reacted::show_reactions;
pub use reactions::{kept_picture, picture};
pub use row::MessageRow;
pub use tools::Allowed;
pub use versions::show_versions;
pub use voters::show_voters;
