//! What's written in a chat by its id, and what it's shown as.

use gpui::ImageSource;
use voicaw_client::editor::Names;

pub trait Known: Names {
    fn is_me(&self, _id: &str) -> bool {
        false
    }
    fn is_my_role(&self, _id: &str) -> bool {
        false
    }
    /// Only of one that `channel` has a name for.
    fn channel_icon(&self, _id: &str) -> Option<&'static str> {
        None
    }
    /// A time as its reader wants it.
    fn time(&self, unix: i64, style: Option<char>) -> String;
    /// The picture of an emoji somebody added.
    fn emoji(&self, id: &str) -> ImageSource;
}
