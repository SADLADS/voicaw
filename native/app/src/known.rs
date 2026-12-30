//! What's written in a chat by its id, and what it's shown as.

use gpui::{ImageSource, SharedString, px};
use voicaw_client::editor::{Names, NoNames};
use voicaw_client::emoji::{Quick, Used};
use voicaw_client::gifs::Gifs;
use voicaw_client::pages::Route;
use voicaw_client::server::Place;
use voicaw_client::suggestions::Mentionable;
use voicaw_client::theme::Colour;

use crate::message_box::Around;
use crate::presence::added;

/// How large a picker shows them.
const EMOJI: f32 = 24.;

pub trait Known: Names {
    fn is_me(&self, _id: &str) -> bool {
        false
    }
    fn is_my_role(&self, _id: &str) -> bool {
        false
    }
    /// Nothing's shown of what they do.
    fn is_blocked(&self, _id: &str) -> bool {
        false
    }
    /// What says that something was pinned also leads to all that is.
    fn tells_of_pins(&self) -> bool {
        true
    }
    /// Nothing but text can be sent there, and there's nothing to add to a message: with a bot.
    fn is_text_only(&self) -> bool {
        false
    }
    /// Who a chat with one person is with. None if it's with several.
    fn other(&self) -> Option<i64> {
        None
    }
    /// The chat it's in, and what that's called.
    fn chat(&self) -> Option<(Route, SharedString)> {
        None
    }
    /// Which a picture of somebody without one starts with.
    fn username(&self, _id: &str) -> Option<String> {
        None
    }
    fn picture(&self, _id: &str) -> Option<ImageSource> {
        None
    }
    /// What their name's written in, by their roles.
    fn shade(&self, _id: &str) -> Option<Colour> {
        None
    }
    /// Only of one that `channel` has a name for.
    fn channel_icon(&self, _id: &str) -> Option<&'static str> {
        None
    }
    /// Whose links are the app's own.
    fn place(&self) -> Place {
        Place::ours()
    }
    /// Where the server's files are, once it's known.
    fn store(&self) -> Option<String> {
        None
    }
    /// How large a file may be once it's encrypted.
    fn largest_upload(&self) -> u64 {
        500 * 1024 * 1024
    }
    /// The page of the app that a link opens, if it's to one.
    fn own_page(&self, _link: &str) -> Option<String> {
        None
    }
    /// The channel that a link's to, if they can see it.
    fn linked_channel(&self, _link: &str) -> Option<String> {
        None
    }
    /// What the emoji somebody added is called now, if it can be used here.
    fn usable_emoji(&self, _id: &str) -> Option<String> {
        None
    }
    /// Who and what's offered for "@" and "#".
    fn mentionable(&self) -> Mentionable {
        Mentionable::default()
    }
    /// How often they use each emoji.
    fn used(&self) -> Option<&Used> {
        None
    }
    /// None if the server has none.
    fn gifs(&self) -> Option<&Gifs> {
        None
    }
    /// The picture of an emoji somebody added.
    fn emoji(&self, id: &str) -> ImageSource;
}

/// Outside of any chat: only whoever's logged in, and the emoji they use.
pub struct Mine {
    pub used: Option<Used>,
    pub store: String,
}

impl Names for Mine {
    fn person(&self, id: &str) -> Option<String> {
        NoNames.person(id)
    }
    fn role(&self, id: &str) -> Option<(String, Option<Colour>)> {
        NoNames.role(id)
    }
    fn channel(&self, id: &str) -> Option<String> {
        NoNames.channel(id)
    }
}

impl Known for Mine {
    fn used(&self) -> Option<&Used> {
        self.used.as_ref()
    }
    fn emoji(&self, id: &str) -> ImageSource {
        added(id, px(EMOJI), &self.store)
    }
}

impl Around for Mine {
    fn label(&self) -> SharedString {
        SharedString::default()
    }
}

/// What they react with most, which can be used here.
pub fn quick(known: &dyn Known, most: usize) -> Vec<Quick> {
    known.used().map(|used| used.quick(most, |id| known.usable_emoji(id))).unwrap_or_default()
}
