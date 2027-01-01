//! The guilds somebody's in: what's in them, what's unread, what's muted, who's in their voice channels, and how they're
//! ordered on the rail (`hooks/useGuildList.js`, `utils/voiceStreams.js`). The server can read all of it.
//!
//! As [`Directory`](crate::directory::Directory), it only knows what it's told: the server's lists ([`Guilds::take`]) and the
//! news ([`Guilds::hear`]), which says what has to be asked again.

mod layout;
mod making;
mod moving;
mod named;
mod overrides;
mod people;
pub mod rail;
mod requests;
mod roles;
mod settings;
#[cfg(test)]
mod tests;
mod webhooks;

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub use layout::{Category, Channel, Group, Guild, InVoice, Layout, Level, Thread, Watched};
pub use making::{
    Draft, LONGEST_CHANNEL_NAME, LONGEST_TOPIC, MayMake, Region, VoiceSettings, as_channel_name,
    ask_regions, change_channel, copy_channel, create_category, create_channel, rename_category,
    roles_below,
};
pub use moving::{Beside, Block, Goes, Moving, category_goes, channel_goes, save_move};
pub use overrides::{Line, Overrides, Whose, ask_overrides, set_override, sync_channel};
pub use people::{Deed, Levels, Listed, Roles, Together, compact};
pub use requests::{
    Change, Earned, Invite, LONGEST_THREAD_NAME, accept_invite, archive_thread, ask_earned,
    ask_guild, ask_members, ask_threads, ask_viewers, change_earned, create_guild, create_invite,
    create_thread, delete_category, delete_channel, delete_thread, do_deed, follow_thread,
    leave_guild, mark_read, move_person, rename_thread, save_rail, set_channel_level,
    set_guild_level, set_mute, set_roles,
};
pub use roles::{
    LONGEST_ROLE_NAME, RoleDraft, change_role, create_role, delete_role, order_roles, with_role_at,
};
pub use settings::{
    ActiveInvite, Banned, GuildChange, GuildIcon, JoinLog, LONGEST_GUILD_NAME, LONGEST_VANITY_CODE,
    Vanity, ask_bans, ask_invites, ask_vanity, change_guild, delete_guild, revoke_invite,
    set_guild_icon, set_vanity, unban,
};
pub use webhooks::{
    LONGEST_WEBHOOK_NAME, Maker, Webhook, WebhookChange, WebhookPicture, ask_webhooks,
    change_webhook, create_webhook, delete_webhook,
};

use crate::pages::Route;
use crate::permissions::{ChannelType, Permissions, roles_of, yes};
use crate::server::{News, person_in};
use crate::theme::Colour;
use rail::{Folder, Item};

/// Those that can be read: a newer server may have some that can't.
fn each<T: DeserializeOwned>(from: &Value) -> Vec<T> {
    let all = from.as_array().into_iter().flatten();
    all.filter_map(|one| T::deserialize(one).ok()).collect()
}

/// What the server has a list of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum List {
    Guilds,
    Folders,
    Unread,
    ChannelMutes,
    CategoryMutes,
    GuildMutes,
    Levels,
    Emoji,
}

impl List {
    pub const ALL: [Self; 8] = [
        Self::Guilds,
        Self::Folders,
        Self::Unread,
        Self::ChannelMutes,
        Self::CategoryMutes,
        Self::GuildMutes,
        Self::Levels,
        Self::Emoji,
    ];
}

/// What's to be done about some news.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    Ask(List),
    /// Once for all the messages that come at about the same time.
    AskSoon(List),
    /// What's in it, for [`Guilds::put`].
    AskGuild(i64),
    /// Who's in it, for [`Guilds::take_members`].
    AskMembers(i64),
    /// Who sees this channel of a guild, for [`Guilds::take_viewers`].
    AskViewers(i64, i64),
    /// They aren't in it any more, or it was deleted.
    Gone(i64),
}

/// What's muted. A category's mute is for all channels in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Muted {
    Guild(i64),
    Category(i64),
    /// Or a thread.
    Channel(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mute {
    guild: i64,
    /// In seconds. None: until it's taken back.
    until: Option<i64>,
}

impl Mute {
    fn is_on(&self, now: i64) -> bool {
        self.until.is_none_or(|until| until > now)
    }
}

/// What's new in a channel or a thread.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Unread {
    #[serde(rename = "channel_id")]
    pub channel: i64,
    #[serde(rename = "guild_id")]
    pub guild: i64,
    pub count: u64,
    /// How many of them mention whoever's logged in.
    #[serde(default)]
    pub mentions: u64,
}

/// One of a guild's own.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Emoji {
    pub id: i64,
    #[serde(rename = "guild_id")]
    pub guild: i64,
    pub name: String,
    #[serde(default, deserialize_with = "yes")]
    pub animated: bool,
}

/// Somebody in a guild. What they're called and look like is in the [`Directory`](crate::directory::Directory).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Member {
    pub id: i64,
    #[serde(default)]
    pub role_ids: Vec<i64>,
    /// What they earned there.
    #[serde(default)]
    pub xp: u64,
    /// In seconds.
    #[serde(default)]
    pub joined_at: Option<i64>,
}

/// Who's in a guild's voice channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Talking {
    /// Whoever's logged in is, on this device or another.
    Us,
    Others,
}

/// Where somebody shares their screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    pub guild: i64,
    pub channel: i64,
    pub channel_name: String,
}

pub struct Guilds {
    me: i64,
    /// The channel that's looked at, and a thread beside it.
    open: Vec<i64>,
    /// The app is: what's open is only read then (`hooks/useInFront.js`).
    is_in_front: bool,
    /// In the rail's order. None until the server's said which there are.
    guilds: Option<Vec<Guild>>,
    /// None until they're known, or known not to come.
    folders: Option<Vec<Folder>>,
    /// Of the guilds that were opened.
    layouts: HashMap<i64, Layout>,
    /// By guild, of those that were opened.
    members: HashMap<i64, HashMap<i64, Member>>,
    /// Of a guild's channel that's open, once it's known.
    viewers: Option<(i64, i64, HashSet<i64>)>,
    unread: Vec<Unread>,
    /// The category of channels in guilds that weren't opened, as far as it was said.
    categories: HashMap<i64, Option<i64>>,
    mutes: HashMap<Muted, Mute>,
    /// Their own level for a channel, and its guild.
    levels: HashMap<i64, (i64, Level)>,
    emoji: HashMap<i64, Vec<Emoji>>,
    /// Who's in which voice channel, by guild: also in those that weren't opened.
    voice: HashMap<i64, HashMap<i64, Vec<i64>>>,
    /// By whose it is.
    streams: HashMap<i64, Stream>,
}

impl Guilds {
    /// `me`: whoever's logged in.
    pub fn new(me: i64) -> Self {
        Self {
            me,
            open: Vec::new(),
            is_in_front: true,
            guilds: None,
            folders: None,
            layouts: HashMap::new(),
            members: HashMap::new(),
            viewers: None,
            unread: Vec::new(),
            categories: HashMap::new(),
            mutes: HashMap::new(),
            levels: HashMap::new(),
            emoji: HashMap::new(),
            voice: HashMap::new(),
            streams: HashMap::new(),
        }
    }

    /// The server's answer to [`List::ask`].
    pub fn take(&mut self, list: List, answer: &Value) {
        let rows = || answer.as_array().into_iter().flatten();
        match list {
            List::Guilds => {
                self.guilds = Some(each(answer));
                self.voice.clear();
                self.streams.clear();
                for row in rows() {
                    let Some(guild) = row["id"].as_i64() else { continue };
                    self.voice.insert(guild, voice_of(&row["voice"]));
                    for stream in row["streams"].as_array().into_iter().flatten() {
                        self.stream(guild, stream);
                    }
                }
            }
            List::Folders => self.folders = Some(each(answer)),
            List::Unread => {
                self.unread = each(answer);
                self.read_open();
                for row in rows() {
                    if let (Some(channel), Some(category)) =
                        (row["channel_id"].as_i64(), row.get("category_id"))
                    {
                        self.categories.insert(channel, category.as_i64());
                    }
                }
            }
            List::ChannelMutes => {
                self.mutes.retain(|what, _| !matches!(what, Muted::Channel(_)));
                rows().for_each(|row| self.mute(row, "channel_id", Muted::Channel));
            }
            List::CategoryMutes => {
                self.mutes.retain(|what, _| !matches!(what, Muted::Category(_)));
                rows().for_each(|row| self.mute(row, "category_id", Muted::Category));
            }
            List::GuildMutes => {
                self.mutes.retain(|what, _| !matches!(what, Muted::Guild(_)));
                rows().for_each(|row| self.mute(row, "guild_id", Muted::Guild));
            }
            List::Levels => {
                self.levels.clear();
                for row in rows() {
                    if let (Some(channel), Some(guild), Ok(level)) = (
                        row["channel_id"].as_i64(),
                        row["guild_id"].as_i64(),
                        Level::deserialize(&row["level"]),
                    ) {
                        self.levels.insert(channel, (guild, level));
                    }
                }
            }
            List::Emoji => {
                self.emoji.clear();
                for emoji in each::<Emoji>(answer) {
                    self.emoji.entry(emoji.guild).or_default().push(emoji);
                }
            }
        }
    }

    /// The folders can't be had: the rail's shown without them, unless they were known before.
    pub fn without_folders(&mut self) {
        self.folders.get_or_insert_default();
    }

    fn mute(&mut self, row: &Value, id: &str, what: fn(i64) -> Muted) {
        if let (Some(id), Some(guild)) = (row[id].as_i64(), row["guild_id"].as_i64()) {
            self.mutes.insert(what(id), Mute { guild, until: row["until"].as_i64() });
        }
    }

    /// `said`: as [`List::Guilds`] has them.
    fn stream(&mut self, guild: i64, said: &Value) {
        if let (Some(who), Some(channel)) = (said["user_id"].as_i64(), said["channel_id"].as_i64())
        {
            let channel_name = said["channel_name"].as_str().unwrap_or_default().to_owned();
            self.streams.insert(who, Stream { guild, channel, channel_name });
        }
    }

    /// A guild as the server has it: one that was made or joined, that's changed, or that was asked for. What's in it is
    /// known from then on, if it's said.
    pub fn put(&mut self, said: &Value) -> Vec<After> {
        let Ok(guild) = Guild::deserialize(said) else { return Vec::new() };
        let id = guild.id;
        let mut after = Vec::new();
        let guilds = self.guilds.get_or_insert_default();
        if let Some(known) = guilds.iter_mut().find(|known| known.id == id) {
            *known = guild;
        } else {
            guilds.push(guild);
            // Its own weren't among those there were.
            after.push(After::Ask(List::Emoji));
        }
        let Some(layout) = Layout::read(said) else { return after };
        let taken = layout.channels.iter().filter(|channel| !channel.voice.is_empty());
        let who = |channel: &Channel| channel.voice.iter().map(|it| it.user_id).collect();
        self.voice.insert(id, taken.map(|channel| (channel.id, who(channel))).collect());
        self.streams.retain(|_, stream| stream.guild != id);
        for channel in &layout.channels {
            for sharer in channel.voice.iter().filter(|it| it.self_stream) {
                let (channel, channel_name) = (channel.id, channel.name.clone());
                self.streams.insert(sharer.user_id, Stream { guild: id, channel, channel_name });
            }
        }
        self.layouts.insert(id, layout);
        after
    }

    /// Before the server says so. False: it's there already, or not there any more.
    pub fn shift(&mut self, guild: i64, what: Moving, goes: &Goes) -> bool {
        self.layouts.get_mut(&guild).is_some_and(|layout| layout.shift(what, goes))
    }

    /// They left it, were taken out, or it's deleted.
    pub fn remove(&mut self, guild: i64) {
        self.guilds.iter_mut().for_each(|guilds| guilds.retain(|it| it.id != guild));
        self.layouts.remove(&guild);
        self.members.remove(&guild);
        self.unread.retain(|it| it.guild != guild);
        self.mutes.retain(|_, mute| mute.guild != guild);
        self.levels.retain(|_, (of, _)| *of != guild);
        self.emoji.remove(&guild);
        self.voice.remove(&guild);
        self.streams.retain(|_, stream| stream.guild != guild);
    }

    /// Somebody's somewhere else now. What comes there isn't unread while they look; the chat itself tells the server. `is_full`: only the
    /// thread is seen, and not the channel it's in.
    pub fn open(&mut self, channel: Option<i64>, thread: Option<i64>, is_full: bool) {
        self.open = channel.filter(|_| !is_full).into_iter().chain(thread).collect();
        self.viewers.take_if(|(_, of, _)| channel != Some(*of));
        self.read_open();
    }

    /// Whether the app is.
    pub fn set_in_front(&mut self, is_in_front: bool) {
        self.is_in_front = is_in_front;
        self.read_open();
    }

    /// Whether whatever comes in the open channel is read at once.
    pub fn is_in_front(&self) -> bool {
        self.is_in_front
    }

    fn is_read(&self, channel: i64) -> bool {
        self.is_in_front && self.open.contains(&channel)
    }

    fn read_open(&mut self) {
        if self.is_in_front {
            self.unread.retain(|it| !self.open.contains(&it.channel));
        }
    }

    /// It was marked as read.
    pub fn read(&mut self, channel: i64) {
        self.unread.retain(|it| it.channel != channel);
    }

    pub fn hear(&mut self, news: &News) -> Vec<After> {
        let News::Event { kind, body } = news else { return Vec::new() };
        let mut after = self.hear_event(kind, body);
        after.extend(self.viewers_after(kind, body));
        after
    }

    fn hear_event(&mut self, kind: &str, body: &Value) -> Vec<After> {
        let id = |name: &str| body[name].as_i64();
        match kind {
            // A new connection: anything before it may have been missed, also in the guilds that are known already.
            "presence_snapshot" => {
                let mut opened: Vec<i64> = self.layouts.keys().copied().collect();
                opened.sort_unstable();
                let mut inside: Vec<i64> = self.members.keys().copied().collect();
                inside.sort_unstable();
                let lists = List::ALL.map(After::Ask).into_iter();
                let opened = opened.into_iter().map(After::AskGuild);
                return lists
                    .chain(opened)
                    .chain(inside.into_iter().map(After::AskMembers))
                    .collect();
            }
            "guild_add" | "guild_update" => return self.put(&body["guild"]),
            "guild_remove" => {
                if let Some(guild) = id("guildId") {
                    self.remove(guild);
                    return vec![After::Gone(guild)];
                }
            }
            "guild_emojis_update" => {
                if let Some(guild) = id("guildId") {
                    self.emoji.insert(guild, each(&body["emojis"]));
                }
            }
            "guild_order" => {
                self.order(&each(&body["guildIds"]));
                if body["folders"].is_array() {
                    self.folders = Some(each(&body["folders"]));
                }
            }
            "guild_channel_mute" | "guild_mute" | "guild_category_mute" => self.take_mute(body),
            "guild_channel_notify" => self.take_level(body),
            "guild_voice_state" => self.hear_voice(body),
            "guild_watch_party" => self.hear_party(body),
            "guild_message_new" => return self.hear_message(body),
            "guild_channel_read" => match id("channelId") {
                Some(channel) if body["allRead"] == true => self.read(channel),
                // Only up to an older one: they're counted again.
                _ => return vec![After::Ask(List::Unread)],
            },
            // It comes right after the message itself.
            "guild_mention" => {
                if let (Some(guild), Some(channel)) = (id("guildId"), id("channelId"))
                    && !self.is_read(channel)
                {
                    match self.unread.iter_mut().find(|it| it.channel == channel) {
                        Some(unread) => unread.mentions += 1,
                        None => self.unread.push(Unread { channel, guild, count: 1, mentions: 1 }),
                    }
                }
            }
            kind if kind.starts_with("guild_member_") => self.hear_member(kind, body),
            kind if kind.starts_with("guild_thread_") => self.hear_thread(kind, body),
            _ => {}
        }
        Vec::new()
    }

    /// The server's answer to [`ask_members`].
    pub fn take_members(&mut self, guild: i64, answer: &Value) {
        let all = each::<Member>(answer).into_iter().map(|member| (member.id, member));
        self.members.insert(guild, all.collect());
    }

    /// Somebody joined, left, earned something or has other roles. Of a guild that wasn't opened, they're asked for when it is.
    fn hear_member(&mut self, kind: &str, body: &Value) {
        let guild = body["guildId"].as_i64().and_then(|guild| self.members.get_mut(&guild));
        let (Some(members), who) = (guild, person_in(body)) else { return };
        match kind {
            "guild_member_add" => {
                if let Ok(member) = Member::deserialize(&body["member"]) {
                    members.insert(member.id, member);
                }
            }
            "guild_member_remove" => {
                who.map(|who| members.remove(&who));
            }
            "guild_member_update" => {
                if let Some(member) = who.and_then(|who| members.get_mut(&who)) {
                    member.role_ids = each(&body["roleIds"]);
                }
            }
            "guild_member_xp" => {
                if let (Some(member), Some(xp)) =
                    (who.and_then(|who| members.get_mut(&who)), body["xp"].as_u64())
                {
                    member.xp = xp;
                }
            }
            _ => {}
        }
    }

    /// Something was muted or not any more, as the server answers and as it tells their other devices.
    pub fn take_mute(&mut self, said: &Value) {
        let Some(guild) = said["guildId"].as_i64() else { return };
        let what = if let Some(channel) = said["channelId"].as_i64() {
            Muted::Channel(channel)
        } else {
            said["categoryId"].as_i64().map_or(Muted::Guild(guild), Muted::Category)
        };
        if said["muted"] == true {
            self.mutes.insert(what, Mute { guild, until: said["until"].as_i64() });
        } else {
            self.mutes.remove(&what);
        }
    }

    /// A channel got a level of its own or lost it, as the server answers and as it tells their other devices.
    pub fn take_level(&mut self, said: &Value) {
        let (Some(guild), Some(channel)) = (said["guildId"].as_i64(), said["channelId"].as_i64())
        else {
            return;
        };
        if let Ok(level) = Level::deserialize(&said["level"]) {
            self.levels.insert(channel, (guild, level));
        } else {
            self.levels.remove(&channel);
        }
    }

    /// Those that aren't in it stay at the end.
    fn order(&mut self, guilds: &[i64]) {
        let place = |guild: &Guild| guilds.iter().position(|id| *id == guild.id);
        if let Some(all) = &mut self.guilds {
            all.sort_by_key(|guild| place(guild).unwrap_or(usize::MAX));
        }
    }

    /// Somebody came into a voice channel, is muted or shares their screen now, or left.
    fn hear_voice(&mut self, body: &Value) {
        let id = |name: &str| body[name].as_i64();
        let (Some(guild), Some(channel), Some(who)) =
            (id("guildId"), id("channelId"), id("userId"))
        else {
            return;
        };
        let state = InVoice::deserialize(&body["state"]).ok();

        if state.as_ref().is_some_and(|state| state.self_stream) {
            let named = body["channelName"].as_str().map(str::to_owned);
            let before = self.streams.remove(&who).map(|stream| stream.channel_name);
            let channel_name = named.or(before).unwrap_or_default();
            self.streams.insert(who, Stream { guild, channel, channel_name });
        } else if self.streams.get(&who).is_some_and(|stream| stream.guild == guild) {
            self.streams.remove(&who);
        }

        // They're in one of a guild's at most.
        let channels = self.voice.entry(guild).or_default();
        channels.values_mut().for_each(|inside| inside.retain(|id| *id != who));
        if state.is_some() {
            channels.entry(channel).or_default().push(who);
        }
        channels.retain(|_, inside| !inside.is_empty());

        let Some(layout) = self.layouts.get_mut(&guild) else { return };
        for it in &mut layout.channels {
            let place = it.voice.iter().position(|inside| inside.user_id == who);
            match (place, state.as_ref().filter(|_| it.id == channel)) {
                (Some(place), Some(state)) => it.voice[place] = state.clone(),
                (None, Some(state)) => it.voice.push(state.clone()),
                (Some(place), None) => {
                    it.voice.remove(place);
                }
                (None, None) => {}
            }
        }
    }

    /// Watch Together started, went on or ended.
    fn hear_party(&mut self, body: &Value) {
        let layout = body["guildId"].as_i64().and_then(|guild| self.layouts.get_mut(&guild));
        let channels = layout.into_iter().flat_map(|layout| &mut layout.channels);
        for channel in channels.filter(|channel| Some(channel.id) == body["channelId"].as_i64()) {
            let party = &body["party"];
            channel.watch_party = Watched::deserialize(&party["current"])
                .ok()
                .map(|watched| Watched { playing: party["playing"] == true, ..watched });
        }
    }

    fn hear_message(&mut self, body: &Value) -> Vec<After> {
        let message = &body["message"];
        let (Some(guild), Some(channel)) =
            (body["guildId"].as_i64(), message["channel_id"].as_i64())
        else {
            return Vec::new();
        };
        let layout = self.layouts.get(&guild);
        let thread = layout.and_then(|layout| layout.thread(channel));
        if message["sender_id"].as_i64() == Some(self.me)
            || self.is_read(channel)
            || thread.is_some_and(|thread| !thread.joined)
        {
            return Vec::new();
        }
        match self.unread.iter_mut().find(|it| it.channel == channel) {
            Some(unread) => unread.count += 1,
            None => self.unread.push(Unread { channel, guild, count: 1, mentions: 0 }),
        }
        // It may be in a muted category: the server's list says which one it's in.
        let is_category = |what: &Muted| matches!(what, Muted::Category(_));
        let has_muted = self.mutes.iter().any(|(it, mute)| is_category(it) && mute.guild == guild);
        if has_muted && self.category(channel).is_none() {
            return vec![After::AskSoon(List::Unread)];
        }
        Vec::new()
    }

    fn hear_thread(&mut self, kind: &str, body: &Value) {
        let layout = body["guildId"].as_i64().and_then(|guild| self.layouts.get_mut(&guild));
        let id = body["threadId"].as_i64();
        match kind {
            "guild_thread_update" => {
                let Some(layout) = layout else { return };
                let Some(thread) = Thread::told(body) else { return };
                let joined = layout.thread(thread.id).is_some_and(|known| known.joined);
                let parent = layout.channel(thread.parent_id).map(|parent| parent.my_permissions);
                if thread.archived {
                    layout.threads.retain(|known| known.id != thread.id);
                } else if let Some(allowed) = parent {
                    layout.threads.retain(|known| known.id != thread.id);
                    let my_permissions = allowed.in_thread();
                    layout.threads.insert(0, Thread { joined, my_permissions, ..thread });
                }
            }
            "guild_thread_delete" => {
                if let Some(layout) = layout {
                    layout.threads.retain(|known| Some(known.id) != id);
                }
                self.unread.retain(|it| Some(it.channel) != id);
            }
            // By themselves, on any device, or by being mentioned.
            "guild_thread_member" => {
                let joined = body["joined"] == true;
                let threads = layout.into_iter().flat_map(|layout| &mut layout.threads);
                threads
                    .filter(|known| Some(known.id) == id)
                    .for_each(|thread| thread.joined = joined);
                if !joined {
                    self.unread.retain(|it| Some(it.channel) != id);
                }
            }
            _ => {}
        }
    }

    /// In the rail's order.
    pub fn all(&self) -> &[Guild] {
        self.guilds.as_deref().unwrap_or_default()
    }

    /// Whether the server's said which there are.
    pub fn are_known(&self) -> bool {
        self.guilds.is_some()
    }

    pub fn guild(&self, id: i64) -> Option<&Guild> {
        self.all().iter().find(|guild| guild.id == id)
    }

    /// None if it wasn't opened yet: [`ask_guild`] has it.
    pub fn layout(&self, guild: i64) -> Option<&Layout> {
        self.layouts.get(&guild)
    }

    /// Those that nobody has opened yet.
    pub fn unopened(&self) -> Vec<i64> {
        let all = self.all().iter().map(|guild| guild.id);
        all.filter(|id| !self.layouts.contains_key(id)).collect()
    }

    /// To what's written in a channel: a voice channel's is beside it.
    pub fn way_to_messages(&self, guild: i64, channel: i64) -> Route {
        let open = self.layout(guild).and_then(|layout| layout.channel(channel));
        match open {
            Some(open) if open.kind == ChannelType::Voice => Route::voice_chat(guild, channel),
            _ => Route::guild(guild, Some(channel)),
        }
    }

    /// The text channels they may write in, of all whose channels are known.
    pub fn destinations(&self) -> impl Iterator<Item = (&Guild, &Channel)> {
        let is_one = |channel: &&Channel| {
            let may = |what| channel.my_permissions.has(what);
            channel.kind == ChannelType::Text
                && may(Permissions::VIEW_CHANNEL)
                && may(Permissions::SEND_MESSAGES)
        };
        self.all().iter().flat_map(move |guild| {
            let channels = self.layout(guild.id).into_iter().flat_map(|layout| &layout.channels);
            channels.filter(is_one).map(move |channel| (guild, channel))
        })
    }

    /// Whether it's known who's in it: [`ask_members`] says so.
    pub fn has_members(&self, guild: i64) -> bool {
        self.members.contains_key(&guild)
    }

    /// The colour of somebody's name there: that of their highest role that has one.
    pub fn shade(&self, guild: i64, person: i64) -> Option<Colour> {
        let member = self.members.get(&guild)?.get(&person)?;
        let mut roles = roles_of(&self.layout(guild)?.roles, &member.role_ids);
        roles.find_map(|role| role.color).map(Colour::solid)
    }

    /// Nothing until the folders are known, so that no guild jumps into one.
    pub fn rail(&self) -> Vec<Item> {
        let guilds: Vec<i64> = self.all().iter().map(|guild| guild.id).collect();
        self.folders.as_ref().map_or(Vec::new(), |folders| rail::build(&guilds, folders))
    }

    /// Gives what's for [`save_rail`]. If that fails, [`List::Guilds`] and [`List::Folders`] are to be asked again.
    pub fn set_rail(&mut self, items: &[Item]) -> (Vec<i64>, Vec<Folder>) {
        let (guilds, folders) = rail::saved(items);
        self.order(&guilds);
        self.folders = Some(folders.clone());
        (guilds, folders)
    }

    /// What it's called, or the guilds in it.
    pub fn folder_name(&self, folder: &Folder) -> String {
        if let Some(name) = folder.name.as_ref().filter(|name| !name.is_empty()) {
            return name.clone();
        }
        let names = folder.guilds.iter().filter_map(|id| Some(self.guild(*id)?.name.as_str()));
        names.collect::<Vec<_>>().join(", ")
    }

    pub fn talking(&self, guild: i64) -> Option<Talking> {
        let channels = self.voice.get(&guild)?;
        let mut all = channels.values().flatten().peekable();
        all.peek()?;
        Some(if all.any(|who| *who == self.me) { Talking::Us } else { Talking::Others })
    }

    pub fn stream_of(&self, person: i64) -> Option<&Stream> {
        self.streams.get(&person)
    }

    pub fn emoji(&self, guild: i64) -> &[Emoji] {
        self.emoji.get(&guild).map_or(&[], Vec::as_slice)
    }

    /// None while it isn't known. Some(None): in no category.
    #[expect(clippy::option_option, reason = "being in none is known too")]
    fn category(&self, channel: i64) -> Option<Option<i64>> {
        let place = self.layouts.values().find_map(|layout| layout.place_of(channel));
        let known = place.map(|channel| channel.category_id);
        known.or_else(|| self.categories.get(&channel).copied())
    }

    /// The mute itself: a channel in a muted category has none of its own. `now`: in seconds.
    fn mute_of(&self, what: Muted, now: i64) -> Option<&Mute> {
        self.mutes.get(&what).filter(|mute| mute.is_on(now))
    }

    /// A channel is as well while its category is, but not while its guild is.
    pub fn is_muted(&self, what: Muted, now: i64) -> bool {
        let is_category = |category| self.mute_of(Muted::Category(category), now).is_some();
        self.has_own_mute(what, now)
            || matches!(what, Muted::Channel(id) if self.category(id).flatten().is_some_and(is_category))
    }

    /// Whether it's muted by itself, so that it can be unmuted.
    pub fn has_own_mute(&self, what: Muted, now: i64) -> bool {
        self.mute_of(what, now).is_some()
    }

    /// None while it isn't muted, or until it's taken back.
    pub fn muted_until(&self, what: Muted) -> Option<i64> {
        self.mutes.get(&what)?.until
    }

    /// When the next mute runs out by itself, and what's unread is something else.
    pub fn next_unmuted(&self, now: i64) -> Option<i64> {
        let on = self.mutes.values().filter(|mute| mute.is_on(now));
        on.filter_map(|mute| mute.until).min()
    }

    /// None: as the guild's.
    pub fn level(&self, channel: i64) -> Option<Level> {
        self.levels.get(&channel).map(|(_, level)| *level)
    }

    /// All of it, muted or not, which is how it's shown inside a guild.
    pub fn unread(&self) -> &[Unread] {
        &self.unread
    }

    /// What's to be told of: not what's muted, unless it mentions them.
    pub fn news(&self, now: i64) -> impl Iterator<Item = &Unread> {
        self.unread.iter().filter(move |it| {
            let is_muted = self.is_muted(Muted::Channel(it.channel), now)
                || self.is_muted(Muted::Guild(it.guild), now);
            !is_muted || it.mentions > 0
        })
    }

    /// Of whoever's logged in, unread, muted or not.
    pub fn mentions(&self, guild: i64) -> u64 {
        self.unread.iter().filter(|it| it.guild == guild).map(|it| it.mentions).sum()
    }
}

/// `{ [channel]: [person] }`: ids are words there.
fn voice_of(said: &Value) -> HashMap<i64, Vec<i64>> {
    let all = said.as_object().into_iter().flatten();
    all.filter_map(|(channel, inside)| Some((channel.parse().ok()?, each(inside)))).collect()
}
