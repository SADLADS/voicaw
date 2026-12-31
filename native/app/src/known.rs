//! What's written in a chat by its id, and what it's shown as.

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, ImageSource, ObjectFit, Pixels, SharedString, StyledImage, img, prelude::*,
};
use voicaw_client::bots;
use voicaw_client::chat::{Message, Parent, Used as UsedCommand, Webhook};
use voicaw_client::editor::{Names, NoNames};
use voicaw_client::emoji::{Quick, Used};
use voicaw_client::gifs::Gifs;
use voicaw_client::guilds::Guilds;
use voicaw_client::pages::Route;
use voicaw_client::server::Place;
use voicaw_client::suggestions::Mentionable;
use voicaw_client::theme::Colour;

use crate::avatar::avatar;
use crate::message_box::Around;
use crate::pictures::{Small, small};
use crate::presence::added;

/// What somebody may do in a chat, besides writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct May {
    pub react: bool,
    pub pin: bool,
    /// What others wrote is theirs to delete.
    pub moderate: bool,
    /// Start threads there.
    pub thread: bool,
}

pub trait Known: Names {
    fn may(&self) -> May {
        May { react: true, pin: true, moderate: false, thread: false }
    }
    /// As [`Known::is_blocked`], for what has no account.
    fn is_webhook_blocked(&self, _id: i64) -> bool {
        false
    }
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
    fn usable_emoji(&self, id: &str) -> Option<String> {
        Some(self.guilds()?.emoji_by_id(id)?.name)
    }
    /// Whose own emoji can be used, too. Not to be held on to.
    fn guilds(&self) -> Option<Ref<'_, Guilds>> {
        None
    }
    /// Who and what's offered for "@" and "#".
    fn mentionable(&self) -> Mentionable {
        Mentionable::default()
    }
    /// What can be chosen under a bot's message.
    fn choices(&self, of: &bots::From) -> Vec<bots::Choice> {
        of.choices(None, [])
    }
    /// How often they use each emoji.
    fn used(&self) -> Option<&Used> {
        None
    }
    /// None if the server has none.
    fn gifs(&self) -> Option<&Gifs> {
        None
    }
    /// The picture of an emoji somebody added, to be drawn `side` across.
    fn emoji(&self, id: &str, side: Pixels) -> ImageSource;
}

/// Outside of any chat: only whoever's logged in, and the emoji they use.
pub struct Mine {
    pub used: Option<Used>,
    pub store: String,
    pub guilds: Rc<RefCell<Guilds>>,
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
    fn store(&self) -> Option<String> {
        Some(self.store.clone())
    }
    fn guilds(&self) -> Option<Ref<'_, Guilds>> {
        Some(self.guilds.borrow())
    }
    fn used(&self) -> Option<&Used> {
        self.used.as_ref()
    }
    fn emoji(&self, id: &str, side: Pixels) -> ImageSource {
        added(id, side, &self.store)
    }
}

impl Around for Mine {
    fn label(&self) -> SharedString {
        SharedString::default()
    }
}

/// Whoever wrote something, as they're shown.
pub struct Author {
    /// None if nobody knows their name.
    pub name: Option<SharedString>,
    pub shade: Option<Colour>,
    /// It isn't somebody with an account.
    webhook: Option<Webhook>,
    id: i64,
    username: Option<String>,
    picture: Option<ImageSource>,
}

impl Author {
    fn new(id: i64, said: Option<&str>, webhook: Option<&Webhook>, known: &dyn Known) -> Self {
        let said = said.map(|name| SharedString::from(name.to_owned()));
        if webhook.is_some() {
            let (username, picture) = (None, None);
            return Self {
                name: said,
                shade: None,
                webhook: webhook.cloned(),
                id,
                username,
                picture,
            };
        }
        let person = id.to_string();
        Self {
            name: known.person(&person).map(Into::into).or(said),
            shade: known.shade(&person),
            webhook: None,
            id,
            username: known.username(&person),
            picture: known.picture(&person),
        }
    }

    pub fn of(message: &Message, known: &dyn Known) -> Self {
        let webhook = message.plain.as_ref().and_then(|plain| plain.webhook.as_ref());
        Self::new(message.by, Some(&message.by_name), webhook, known)
    }

    /// Of what a message answers. None if that's gone.
    pub fn of_parent(parent: &Parent, known: &dyn Known) -> Option<Self> {
        let id = parent.by.or(parent.webhook.as_ref().map(|_| 0))?;
        Some(Self::new(id, parent.by_name.as_deref(), parent.webhook.as_ref(), known))
    }

    /// Of a command that was used.
    pub fn of_command(used: &UsedCommand, known: &dyn Known) -> Self {
        Self::new(used.by.unwrap_or_default(), Some(&used.by_name), None, known)
    }

    pub fn is_webhook(&self) -> bool {
        self.webhook.is_some()
    }

    /// Round, `side` across. A webhook's may be another site's, which isn't told where it's shown.
    pub fn face(self, side: Pixels) -> AnyElement {
        let Some(webhook) = self.webhook else {
            let name = self.username.or_else(|| self.name.map(|name| name.to_string()));
            return avatar(self.id, name.unwrap_or_default(), self.picture, side);
        };
        let nobody = small(Small::Nobody, side);
        let picture = webhook.picture.map(|url| small(Small::Site(url.to_string()), side));
        let broken = nobody.clone();
        img(picture.unwrap_or(nobody))
            .size(side)
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .with_fallback(move || img(broken.clone()).size(side).rounded_full().into_any_element())
            .into_any_element()
    }
}

/// Whether what a message says is hidden: whoever it's from is blocked.
pub fn hides(message: &Message, known: &dyn Known) -> bool {
    let webhook = message.plain.as_ref().and_then(|plain| plain.webhook.as_ref());
    !message.is_notice()
        && match webhook {
            Some(webhook) => known.is_webhook_blocked(webhook.id),
            None => known.is_blocked(&message.by.to_string()),
        }
}

/// What they react with most, which can be used here.
pub fn quick(known: &dyn Known, most: usize) -> Vec<Quick> {
    known.used().map(|used| used.quick(most, |id| known.usable_emoji(id))).unwrap_or_default()
}
