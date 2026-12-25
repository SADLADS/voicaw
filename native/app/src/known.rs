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
    /// The page of the app that a link opens, if it's to one.
    fn own_page(&self, _link: &str) -> Option<String> {
        None
    }
    /// The channel that a link's to, if they can see it.
    fn linked_channel(&self, _link: &str) -> Option<String> {
        None
    }
    /// The picture of an emoji somebody added.
    fn emoji(&self, id: &str) -> ImageSource;
}
