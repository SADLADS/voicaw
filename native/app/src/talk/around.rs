//! Who there is and what they're called, for the messages and the message box of a direct chat, one's own notes, a group or a
//! guild's channel.

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use gpui::{ImageSource, Pixels, SharedString, px};
use voicaw_client::bots;
use voicaw_client::chat::channel_link;
use voicaw_client::directory::Directory;
use voicaw_client::editor::Names;
use voicaw_client::emoji::Used;
use voicaw_client::gifs::Gifs;
use voicaw_client::guilds::{Channel, Guilds, Layout};
use voicaw_client::pages::Route;
use voicaw_client::permissions::{ChannelType, Permissions};
use voicaw_client::server::{Config, Place};
use voicaw_client::suggestions::{Mentionable, Person};
use voicaw_client::theme::Colour;

use crate::channels::sign_of;
use crate::home::picture_of;
use crate::known::{Known, May};
use crate::message_box::Around;
use crate::presence::added;

/// How large a message has somebody's picture.
const PICTURE: f32 = 44.;

pub struct Between {
    pub directory: Rc<RefCell<Directory>>,
    pub guilds: Rc<RefCell<Guilds>>,
    pub of: Route,
    pub place: Place,
    pub used: Used,
    pub gifs: Gifs,
    pub config: RefCell<Rc<Config>>,
    pub name: RefCell<SharedString>,
    /// What the message box is called.
    pub label: RefCell<SharedString>,
    /// Asks for the guilds that weren't opened yet: there's a channel that isn't known.
    pub seek: Box<dyn Fn()>,
}

impl Between {
    /// Whom a bot's chat is with.
    pub fn bot(&self) -> Option<i64> {
        let Route::Bot(id) = self.of else { return None };
        self.directory.borrow().bot(id).map(|it| it.bot_id)
    }

    pub fn is_thread(&self) -> bool {
        matches!(self.of, Route::Guild { thread: Some(_), .. })
    }

    /// The guild and the channel, if it's one's or a thread's in it.
    pub fn in_guild(&self) -> Option<(i64, i64)> {
        let Route::Guild { guild, channel, .. } = self.of else { return None };
        Some((guild, channel?))
    }

    /// Which guild's channel or thread it is, or which guild itself.
    fn guild(&self) -> Option<i64> {
        let Route::Guild { guild, .. } = self.of else { return None };
        Some(guild)
    }

    fn with_layout<T>(&self, read: impl FnOnce(&Layout) -> Option<T>) -> Option<T> {
        read(self.guilds.borrow().layout(self.guild()?)?)
    }

    /// Those of the guild that can be written in, as they're listed.
    pub fn written_in(&self) -> Vec<(i64, String)> {
        let is_written_in =
            |it: &&Channel| matches!(it.kind, ChannelType::Text | ChannelType::Voice);
        let all = self.with_layout(|layout| {
            let all = layout.channels.iter().filter(is_written_in);
            Some(all.map(|it| (it.id, it.name.clone())).collect())
        });
        all.unwrap_or_default()
    }

    /// Whether what's in it isn't for everybody to see.
    pub fn is_nsfw(&self, channel: i64) -> bool {
        self.with_layout(|layout| Some(layout.channel(channel)?.nsfw)) == Some(true)
    }

    /// Of the same guild.
    pub fn name_of(&self, channel: i64) -> Option<String> {
        self.with_layout(|layout| Some(layout.channel(channel)?.name.clone()))
    }

    /// Of any guild.
    fn with_channel<T>(&self, id: i64, read: impl FnOnce(i64, &Channel) -> T) -> Option<T> {
        let guilds = self.guilds.borrow();
        let found = guilds.channel(id).map(|(guild, channel)| read(guild, channel));
        if found.is_none() {
            (self.seek)();
        }
        found
    }

    /// Of a guild's channel, which this is or a thread of.
    pub fn channel_name(&self) -> String {
        self.in_guild().and_then(|(_, channel)| self.name_of(channel)).unwrap_or_default()
    }

    /// Where one that's mentioned is.
    pub fn way_to(&self, id: &str) -> Option<Route> {
        let id = id.parse().ok()?;
        self.with_channel(id, |guild, _| Route::guild(guild, Some(id)))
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
    fn role(&self, id: &str) -> Option<(String, Option<Colour>)> {
        let id: i64 = id.parse().ok()?;
        self.with_layout(|layout| {
            let role = layout.roles.iter().find(|role| role.id == id && !role.is_everyone)?;
            Some((role.name.clone(), role.color.map(Colour::solid)))
        })
    }
    fn channel(&self, id: &str) -> Option<String> {
        let id = id.parse().ok()?;
        self.with_channel(id, |_, channel| channel.name.clone())
    }
}

impl Known for Between {
    fn may(&self) -> May {
        let of_channel = self.with_layout(|layout| {
            let channel = layout.channel(self.in_guild()?.1)?;
            let may = channel.my_permissions;
            Some(May {
                react: may.has(Permissions::ADD_REACTIONS),
                pin: may.has(Permissions::PIN_MESSAGES),
                moderate: may.has(Permissions::MANAGE_MESSAGES),
                // There are none in threads, nor in voice channels.
                thread: !self.is_thread()
                    && channel.kind == ChannelType::Text
                    && may.has(Permissions::CREATE_THREADS),
            })
        });
        // Nothing in a channel that's gone.
        let nothing = May { react: false, pin: false, moderate: false, thread: false };
        let usual = May { react: true, pin: true, ..nothing };
        of_channel.unwrap_or(if self.guild().is_some() { nothing } else { usual })
    }
    fn is_my_role(&self, id: &str) -> bool {
        let is_mine = |id| self.with_layout(|layout| Some(layout.my_role_ids.contains(&id)));
        id.parse().ok().and_then(is_mine) == Some(true)
    }
    fn is_webhook_blocked(&self, id: i64) -> bool {
        self.directory.borrow().is_webhook_blocked(id)
    }
    fn shade(&self, id: &str) -> Option<Colour> {
        self.guilds.borrow().shade(self.guild()?, id.parse().ok()?)
    }
    fn channel_icon(&self, id: &str) -> Option<&'static str> {
        let id = id.parse().ok()?;
        self.with_channel(id, |_, channel| sign_of(channel.kind))
    }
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
    fn linked_channel(&self, link: &str) -> Option<String> {
        let (guild, channel) = channel_link(link, &self.place)?;
        let is_there = self.with_channel(channel, |of, _| of == guild)?;
        is_there.then(|| channel.to_string())
    }
    fn guilds(&self) -> Option<Ref<'_, Guilds>> {
        Some(self.guilds.borrow())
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
            Route::Guild { guild, channel, .. } => {
                self.guilds.borrow().people(*guild, channel.unwrap_or_default())
            }
            Route::Bot(id) => {
                directory.bot(*id).map(|it| it.bot_id).into_iter().chain([me]).collect()
            }
            _ => vec![me],
        };
        let others = match &self.of {
            Route::Guild { guild, .. } => self.guilds.borrow().mentionable(*guild),
            _ => Mentionable::default(),
        };
        let people = all.iter().filter_map(|id| {
            let profile = directory.profile(*id)?;
            let (name, username) = (profile.name().to_owned(), profile.username.clone());
            Some(Person { id: *id, name, username })
        });
        Mentionable { people: people.collect(), ..others }
    }
    fn choices(&self, of: &bots::From) -> Vec<bots::Choice> {
        let Some((guild, _)) = self.in_guild() else { return of.choices(None, []) };
        let (guilds, directory) = (self.guilds.borrow(), self.directory.borrow());
        let people = guilds.members(guild).map(|id| (id, directory.name(id).to_owned()));
        of.choices(guilds.layout(guild), people)
    }
    fn used(&self) -> Option<&Used> {
        Some(&self.used)
    }
    fn gifs(&self) -> Option<&Gifs> {
        self.config.borrow().has_gifs.then_some(&self.gifs)
    }
    fn emoji(&self, id: &str, side: Pixels) -> ImageSource {
        added(id, side, &self.store_address())
    }
}

impl Around for Between {
    fn label(&self) -> SharedString {
        self.label.borrow().clone()
    }
}
