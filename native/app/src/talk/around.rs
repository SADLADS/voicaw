//! Who there is and what they're called, for the messages and the message box of a direct chat, one's own notes or a group.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{ImageSource, SharedString, px};
use voicaw_client::directory::Directory;
use voicaw_client::editor::Names;
use voicaw_client::emoji::Used;
use voicaw_client::gifs::Gifs;
use voicaw_client::pages::Route;
use voicaw_client::server::{Config, Place};
use voicaw_client::suggestions::{Mentionable, Person};
use voicaw_client::theme::Colour;

use crate::home::picture_of;
use crate::known::Known;
use crate::message_box::Around;
use crate::presence::added;

/// How large a message has somebody's picture, and a picker an emoji.
const PICTURE: f32 = 44.;
const EMOJI: f32 = 24.;

pub struct Between {
    pub directory: Rc<RefCell<Directory>>,
    pub of: Route,
    pub place: Place,
    pub used: Used,
    pub gifs: Gifs,
    pub config: RefCell<Rc<Config>>,
    pub name: RefCell<SharedString>,
    /// What the message box is called.
    pub label: RefCell<SharedString>,
}

impl Between {
    /// Whom a bot's chat is with.
    pub fn bot(&self) -> Option<i64> {
        let Route::Bot(id) = self.of else { return None };
        self.directory.borrow().bot(id).map(|it| it.bot_id)
    }

    fn store_address(&self) -> String {
        self.config.borrow().s3_endpoint.clone()
    }
}

impl Names for Between {
    fn person(&self, id: &str) -> Option<String> {
        let directory = self.directory.borrow();
        let name = directory.name(id.parse().ok()?);
        (!name.is_empty()).then(|| name.to_owned())
    }
    fn role(&self, _: &str) -> Option<(String, Option<Colour>)> {
        None
    }
    fn channel(&self, _: &str) -> Option<String> {
        None
    }
}

impl Known for Between {
    fn is_me(&self, id: &str) -> bool {
        id.parse() == Ok(self.directory.borrow().me())
    }
    fn is_blocked(&self, id: &str) -> bool {
        id.parse().is_ok_and(|id| self.directory.borrow().is_blocked(id))
    }
    fn tells_of_pins(&self) -> bool {
        self.of != Route::Notes
    }
    fn is_text_only(&self) -> bool {
        matches!(self.of, Route::Bot(_))
    }
    fn other(&self) -> Option<i64> {
        match self.of {
            Route::Direct(person) => Some(person),
            Route::Notes => Some(self.directory.borrow().me()),
            _ => None,
        }
    }
    fn chat(&self) -> Option<(Route, SharedString)> {
        Some((self.of.clone(), self.name.borrow().clone()))
    }
    fn username(&self, id: &str) -> Option<String> {
        let directory = self.directory.borrow();
        Some(directory.profile(id.parse().ok()?)?.username.clone())
    }
    fn picture(&self, id: &str) -> Option<ImageSource> {
        let (directory, store) = (self.directory.borrow(), self.store_address());
        picture_of(&directory, id.parse().ok()?, px(PICTURE), &store)
    }
    fn place(&self) -> Place {
        self.place.clone()
    }
    fn store(&self) -> Option<String> {
        Some(self.store_address()).filter(|store| !store.is_empty())
    }
    fn largest_upload(&self) -> u64 {
        self.config.borrow().largest_upload
    }
    fn own_page(&self, link: &str) -> Option<String> {
        self.place.own_page(link)
    }
    fn mentionable(&self) -> Mentionable {
        let directory = self.directory.borrow();
        let me = directory.me();
        let all = match &self.of {
            Route::Direct(person) => vec![*person, me],
            Route::Group(id) => {
                let group = directory.group(id);
                group.into_iter().flat_map(|it| &it.members).map(|member| member.id).collect()
            }
            Route::Bot(id) => {
                directory.bot(*id).map(|it| it.bot_id).into_iter().chain([me]).collect()
            }
            _ => vec![me],
        };
        let people = all.iter().filter_map(|id| {
            let profile = directory.profile(*id)?;
            let (name, username) = (profile.name().to_owned(), profile.username.clone());
            Some(Person { id: *id, name, username })
        });
        Mentionable { people: people.collect(), ..Mentionable::default() }
    }
    fn used(&self) -> Option<&Used> {
        Some(&self.used)
    }
    fn gifs(&self) -> Option<&Gifs> {
        self.config.borrow().has_gifs.then_some(&self.gifs)
    }
    fn emoji(&self, id: &str) -> ImageSource {
        added(id, px(EMOJI), &self.store_address())
    }
}

impl Around for Between {
    fn label(&self) -> SharedString {
        self.label.borrow().clone()
    }
}
