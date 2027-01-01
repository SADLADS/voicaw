//! Who there is, and what's going on with them: the people, friends and who asks to be one, who's blocked, who's here,
//! the groups and bots that are talked to, and what's unread (`Layout.jsx`, `utils/friends.js`, `hooks/useGroupList.js`,
//! `hooks/useBotDmList.js`, `hooks/useConversationSettings.js`...).
//!
//! It only knows what it's told: the server's lists ([`Directory::take`]) and the news ([`Directory::hear`]), which says what has
//! to be asked again.

mod friends;
mod profile;
mod requests;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub use friends::{Among, Friends, Relation, Request};
pub use profile::{Activity, Profile, Status};
pub use requests::{
    Asked, Change, add_friend, add_friend_by_name, change_setting, delete_conversation, mark_read,
    message_bot, remove_friend, set_blocked, set_own_status, set_webhook_blocked,
};

use crate::chat::{CallLog, GroupRow, Person};
use crate::encryption::Picture;
use crate::i18n::Language;
use crate::pages::Route;
use crate::server::{News, person_in};

/// What the server has a list of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum List {
    Me,
    People,
    Unread,
    Groups,
    Bots,
    Friends,
    Blocks,
    Settings,
}

impl List {
    pub const ALL: [Self; 8] = [
        Self::Me,
        Self::People,
        Self::Unread,
        Self::Groups,
        Self::Bots,
        Self::Friends,
        Self::Blocks,
        Self::Settings,
    ];
}

/// Whether an answer's from when the server could last be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept(pub bool);

/// What's to be done about some news.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    Ask(List),
    /// It has new keys, which have to be on this device for its messages to be read while it's closed.
    OpenGroup(String),
    /// We aren't in it any more, or it was deleted.
    Gone(Route),
}

/// A webhook whose messages are blocked.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct BlockedWebhook {
    pub id: i64,
    pub name: Option<String>,
    pub guild_id: Option<i64>,
    pub guild_name: Option<String>,
}

/// A conversation with a bot. The server can read it.
#[derive(Clone, Debug, Deserialize)]
pub struct BotRow {
    pub id: i64,
    pub bot_id: i64,
    pub last_timestamp: Option<i64>,
    #[serde(default)]
    pub unread: u64,
    pub last_unread_sender_id: Option<i64>,
    pub last_unread_timestamp: Option<i64>,
}

#[derive(Deserialize)]
struct UnreadRow {
    from_user_id: i64,
    count: u64,
    last_timestamp: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
struct Setting {
    pinned_at: Option<i64>,
    #[serde(default)]
    muted: bool,
    mute_until: Option<i64>,
}

impl Setting {
    fn is_muted(&self, now: i64) -> bool {
        self.muted && self.mute_until.is_none_or(|until| until > now)
    }
}

/// What a group's called and looks like, which only its members can read.
#[derive(Default)]
struct Look {
    /// The newest that was tried.
    version: i64,
    name: String,
    picture: Option<Picture>,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    /// Never anything but a person, a group or a bot.
    pub route: Route,
    pub unread: u64,
    pub is_pinned: bool,
    pub is_muted: bool,
    pub is_open: bool,
    /// It's open in front of them, so whatever comes is read at once.
    pub is_read: bool,
}

impl Conversation {
    /// Whether there's something to look at.
    pub fn has_dot(&self) -> bool {
        self.unread > 0 && !self.is_read && !self.is_muted
    }
}

/// Something unread, for the rail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread {
    pub route: Route,
    /// Who wrote the newest.
    pub from: i64,
    pub count: u64,
    at: i64,
}

/// Those that can be read: a newer server may have some that can't.
fn each<T: DeserializeOwned>(from: &Value) -> Vec<T> {
    let all = from.as_array().into_iter().flatten();
    all.filter_map(|one| T::deserialize(one).ok()).collect()
}

/// By people's ids, which are words in JSON.
fn by_person<T>(from: &Value, read: impl Fn(&Value) -> Option<T>) -> HashMap<i64, T> {
    let all = from.as_object().into_iter().flatten();
    all.filter_map(|(id, value)| Some((id.parse().ok()?, read(value)?))).collect()
}

pub struct Directory {
    me: i64,
    open: Option<Route>,
    is_in_front: bool,
    /// The latest conversation first, as the server has them.
    people: Vec<Person>,
    profiles: HashMap<i64, Profile>,
    /// As the lists said, until there's been news of who's here.
    listed: HashMap<i64, Status>,
    /// Whoever isn't here isn't in it.
    here: Option<HashMap<i64, Status>>,
    last_online: HashMap<i64, i64>,
    activities: HashMap<i64, Vec<Activity>>,
    unread: Vec<UnreadRow>,
    groups: Vec<GroupRow>,
    looks: HashMap<String, Look>,
    bots: Vec<BotRow>,
    friends: Friends,
    blocked: HashSet<i64>,
    webhooks: Vec<BlockedWebhook>,
    settings: HashMap<(String, String), Setting>,
    /// Which lists there have been.
    taken: HashSet<List>,
    /// How often somebody's looked different.
    faces: u64,
}

impl Directory {
    /// `me`: whoever's logged in.
    pub fn new(me: i64) -> Self {
        Self {
            me,
            open: None,
            is_in_front: true,
            people: Vec::new(),
            profiles: HashMap::new(),
            listed: HashMap::new(),
            here: None,
            last_online: HashMap::new(),
            activities: HashMap::new(),
            unread: Vec::new(),
            groups: Vec::new(),
            looks: HashMap::new(),
            bots: Vec::new(),
            friends: Friends::default(),
            blocked: HashSet::new(),
            webhooks: Vec::new(),
            settings: HashMap::new(),
            taken: HashSet::new(),
            faces: 0,
        }
    }

    /// The server's answer to [`List::ask`], or to a change.
    pub fn take(&mut self, list: List, answer: &Value, Kept(is_kept): Kept) {
        self.taken.insert(list);
        match list {
            List::Me => self.meet(answer),
            List::People => {
                self.people = each(answer);
                self.listed.clear();
                for person in answer.as_array().into_iter().flatten() {
                    self.meet(person);
                    let Some(id) = person["id"].as_i64() else { continue };
                    if let Some(at) = person["last_online"].as_i64() {
                        self.last_online.insert(id, at);
                    }
                    // Who was here then says nothing about now.
                    if let Ok(status) = Status::deserialize(&person["status"])
                        && !is_kept
                    {
                        self.listed.insert(id, status);
                    }
                }
            }
            List::Unread => self.unread = each(answer),
            List::Groups => {
                self.groups = each(answer);
                for group in answer.as_array().into_iter().flatten() {
                    self.meet_members(group);
                }
                self.read_open();
            }
            List::Bots => {
                self.bots = each(answer);
                for row in answer.as_array().into_iter().flatten() {
                    self.meet(&row["bot"]);
                }
                self.read_open();
            }
            List::Friends => self.friends = Friends::read(answer),
            List::Blocks => {
                let blocked = each(&answer["blocked"]).into_iter().collect();
                self.faces += u64::from(self.blocked != blocked);
                self.blocked = blocked;
                self.webhooks = each(&answer["webhooks"]);
            }
            List::Settings => {
                self.settings.clear();
                for setting in answer.as_array().into_iter().flatten() {
                    self.take_setting(setting);
                }
            }
        }
    }

    /// Whether the server's ever given it.
    pub fn has(&self, list: List) -> bool {
        self.taken.contains(&list)
    }

    /// One conversation's.
    pub fn take_setting(&mut self, answer: &Value) {
        let (Some(kind), Some(target)) = (answer["kind"].as_str(), answer["target"].as_str())
        else {
            return;
        };
        let Ok(setting) = Setting::deserialize(answer) else { return };
        let key = (kind.to_owned(), target.to_owned());
        if setting.pinned_at.is_some() || setting.muted {
            self.settings.insert(key, setting);
        } else {
            self.settings.remove(&key);
        }
    }

    /// Whatever the server says of somebody.
    pub fn meet(&mut self, said: &Value) {
        if let Some(id) = said["id"].as_i64() {
            let known = self.profiles.entry(id).or_default();
            let before = known.clone();
            known.merge(said);
            self.faces += u64::from(*known != before);
        }
    }

    fn meet_members(&mut self, group: &Value) {
        for member in group["members"].as_array().into_iter().flatten() {
            self.meet(member);
        }
    }

    /// Somebody's somewhere else now.
    pub fn open(&mut self, route: Option<Route>) {
        self.open = route;
        self.read_open();
    }

    /// Whether the app is: what's open is only read then (`hooks/useInFront.js`).
    pub fn set_in_front(&mut self, is_in_front: bool) {
        self.is_in_front = is_in_front;
        self.read_open();
    }

    /// Where whatever comes is read at once.
    fn reads(&self) -> Option<&Route> {
        self.open.as_ref().filter(|_| self.is_in_front)
    }

    /// The chat itself tells the server.
    fn read_open(&mut self) {
        match self.reads().cloned() {
            Some(Route::Group(open)) => {
                let open = self.groups.iter_mut().find(|group| group.id == open);
                open.into_iter().for_each(|group| group.unread = 0);
            }
            Some(Route::Bot(open)) => {
                let open = self.bots.iter_mut().find(|bot| bot.id == open);
                open.into_iter().for_each(|bot| bot.unread = 0);
            }
            _ => {}
        }
    }

    /// It was marked as read, by [`mark_read`].
    pub fn read(&mut self, conversation: &Route) {
        match conversation {
            Route::Direct(person) => self.unread.retain(|row| row.from_user_id != *person),
            Route::Group(id) => {
                let read = self.groups.iter_mut().find(|group| group.id == *id);
                read.into_iter().for_each(|group| group.unread = 0);
            }
            Route::Bot(id) => {
                let read = self.bots.iter_mut().find(|bot| bot.id == *id);
                read.into_iter().for_each(|bot| bot.unread = 0);
            }
            _ => {}
        }
    }

    pub fn hear(&mut self, news: &News) -> Vec<After> {
        let News::Event { kind, body } = news else { return Vec::new() };
        match kind.as_str() {
            // A new connection: anything before it may have been missed.
            "presence_snapshot" => {
                self.here = Some(by_person(&body["statuses"], |it| Status::deserialize(it).ok()));
                let doing = by_person(&body["activities"], |it| Some(each::<Activity>(it)));
                self.activities = doing.into_iter().filter(|(_, all)| !all.is_empty()).collect();
                return List::ALL.map(After::Ask).to_vec();
            }
            "user_status" => self.hear_status(body),
            "user_activities" => {
                if let Some(id) = person_in(body) {
                    let doing = each::<Activity>(&body["activities"]);
                    if doing.is_empty() {
                        self.activities.remove(&id);
                    } else {
                        self.activities.insert(id, doing);
                    }
                }
            }
            "user_profile" => self.meet(&body["user"]),
            "guild_member_add" => self.meet(&body["member"]),
            "friends" => self.friends = Friends::read(body),
            "blocks" => self.take(List::Blocks, body, Kept(false)),
            "conversation_settings" => self.take_setting(&body["setting"]),
            "new_dm" => return self.hear_direct(&body["message"]),
            // It may have been unread.
            "delete_dm" => return vec![After::Ask(List::Unread)],
            "dm_read" => {
                if let Some(person) = person_in(body) {
                    self.read(&Route::Direct(person));
                }
            }
            kind if kind.starts_with("group_dm_") => return self.hear_group(kind, body),
            kind if kind.starts_with("bot_dm_") => return self.hear_bot(kind, body),
            _ => {}
        }
        Vec::new()
    }

    fn hear_status(&mut self, body: &Value) {
        let Some(id) = person_in(body) else { return };
        let status = Status::deserialize(&body["status"]).unwrap_or_default();
        self.listed.insert(id, status);
        if let Some(here) = &mut self.here {
            if status == Status::Offline {
                here.remove(&id);
            } else {
                here.insert(id, status);
            }
        }
        if let Some(at) = body["lastOnline"].as_i64() {
            self.last_online.insert(id, at);
        }
    }

    /// Sent or received: that conversation's the latest.
    fn hear_direct(&mut self, message: &Value) -> Vec<After> {
        let mut after = vec![After::Ask(List::Unread)];
        let who = |field: &str| message[field].as_i64();
        let others = [who("sender_id"), who("recipient_id")];
        let other = others.into_iter().flatten().find(|who| *who != self.me);
        let (Some(other), Some(at)) = (other, who("timestamp")) else { return after };
        let Some(place) = self.people.iter().position(|person| person.id == other) else {
            // They signed up since.
            after.push(After::Ask(List::People));
            return after;
        };
        if self.people[place].last_timestamp.is_some_and(|last| last >= at) {
            return after;
        }
        let mut person = self.people.remove(place);
        person.last_timestamp = Some(at);
        let place = self.people.iter().position(|it| it.last_timestamp.is_none_or(|it| it <= at));
        self.people.insert(place.unwrap_or(self.people.len()), person);
        after
    }

    fn hear_group(&mut self, kind: &str, body: &Value) -> Vec<After> {
        let id = body["groupId"].as_str().unwrap_or_default();
        let is_read = matches!(self.reads(), Some(Route::Group(open)) if open == id);
        match kind {
            "group_dm_add" | "group_dm_update" => self.put_group(&body["group"]),
            "group_dm_epoch" => return vec![After::OpenGroup(id.to_owned())],
            "group_dm_read" if body["allRead"].as_bool() == Some(true) => {
                self.read(&Route::Group(id.to_owned()));
            }
            // Only up to an older one: it's counted again.
            "group_dm_read" => return vec![After::Ask(List::Groups)],
            "group_dm_remove" => {
                return vec![After::Gone(self.left(id))];
            }
            "group_dm_message_new" => {
                let message = &body["message"];
                let by = message["sender_id"].as_i64();
                // A call that we were in is no news.
                let call = message["system"].as_str().filter(|system| *system == "call");
                let call = call.and_then(|_| CallLog::read(message["content"].as_str()?));
                let was_there = call.is_some_and(|call| call.was_joined_by(self.me));
                let is_unread = by != Some(self.me) && !is_read && !was_there;
                let Some(group) = self.groups.iter_mut().find(|group| group.id == id) else {
                    return vec![After::Ask(List::Groups)];
                };
                group.last_timestamp = message["timestamp"].as_i64();
                if is_unread {
                    group.unread += 1;
                    group.last_unread_sender_id = by;
                    group.last_unread_timestamp = group.last_timestamp;
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// We aren't in it any more. Gives where it was.
    pub fn left(&mut self, group: &str) -> Route {
        self.groups.retain(|known| known.id != group);
        self.looks.remove(group);
        Route::Group(group.to_owned())
    }

    /// A conversation with a bot was deleted.
    pub fn forget_bot(&mut self, conversation: i64) -> Route {
        self.bots.retain(|bot| bot.id != conversation);
        Route::Bot(conversation)
    }

    /// As the server tells of it, or as it's just been made.
    pub fn put_group(&mut self, group: &Value) {
        let Ok(row) = GroupRow::deserialize(group) else { return };
        self.meet_members(group);
        match self.groups.iter_mut().find(|known| known.id == row.id) {
            Some(known) => *known = row,
            None => self.groups.insert(0, row),
        }
        self.read_open();
    }

    /// One with a bot, new or not, as the server has it. Gives where it is.
    pub fn talks_to(&mut self, row: &Value) -> Option<Route> {
        let bot = BotRow::deserialize(row).ok()?;
        self.meet(&row["bot"]);
        let route = Route::Bot(bot.id);
        match self.bots.iter_mut().find(|known| known.id == bot.id) {
            Some(known) => *known = bot,
            None => self.bots.push(bot),
        }
        Some(route)
    }

    fn hear_bot(&mut self, kind: &str, body: &Value) -> Vec<After> {
        let Some(id) = body["dmId"].as_i64() else { return Vec::new() };
        let is_read = self.reads() == Some(&Route::Bot(id));
        match kind {
            "bot_dm_message_new" => {
                let message = &body["message"];
                // One that the bot's just started.
                let Some(bot) = self.bots.iter_mut().find(|bot| bot.id == id) else {
                    return vec![After::Ask(List::Bots)];
                };
                bot.last_timestamp = message["timestamp"].as_i64();
                let by = message["sender_id"].as_i64();
                if by != Some(self.me) && !is_read {
                    bot.unread += 1;
                    bot.last_unread_sender_id = by;
                    bot.last_unread_timestamp = bot.last_timestamp;
                }
            }
            "bot_dm_read" => self.read(&Route::Bot(id)),
            "bot_dm_delete" => return vec![After::Gone(self.forget_bot(id))],
            _ => {}
        }
        Vec::new()
    }

    pub fn me(&self) -> i64 {
        self.me
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn person(&self, id: i64) -> Option<&Person> {
        self.people.iter().find(|person| person.id == id)
    }

    pub fn group(&self, id: &str) -> Option<&GroupRow> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn bot(&self, conversation: i64) -> Option<&BotRow> {
        self.bots.iter().find(|bot| bot.id == conversation)
    }

    pub fn profile(&self, id: i64) -> Option<&Profile> {
        self.profiles.get(&id)
    }

    /// Another one whenever somebody's called or looks different, or is blocked or not any more.
    pub fn faces(&self) -> u64 {
        self.faces
    }

    /// Empty for somebody who isn't known.
    pub fn name(&self, id: i64) -> &str {
        self.profile(id).map_or("", Profile::name)
    }

    pub fn status(&self, id: i64) -> Status {
        self.here.as_ref().unwrap_or(&self.listed).get(&id).copied().unwrap_or_default()
    }

    /// In seconds. None if they never were, as far as anybody knows.
    pub fn last_online(&self, id: i64) -> Option<i64> {
        self.last_online.get(&id).copied()
    }

    pub fn activities(&self, id: i64) -> &[Activity] {
        self.activities.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn friends(&self) -> &Friends {
        &self.friends
    }

    pub fn is_blocked(&self, id: i64) -> bool {
        self.blocked.contains(&id)
    }

    pub fn is_webhook_blocked(&self, id: i64) -> bool {
        self.webhooks.iter().any(|webhook| webhook.id == id)
    }

    pub fn blocked_webhooks(&self) -> &[BlockedWebhook] {
        &self.webhooks
    }

    /// The groups whose name or picture isn't known as it is now: [`Chats::group_look`](crate::chat::Chats::group_look)
    /// has them, for [`Directory::set_look`].
    pub fn unread_looks(&self) -> Vec<GroupRow> {
        let is_known = |group: &GroupRow| {
            self.looks.get(&group.id).is_some_and(|look| look.version >= group.version())
        };
        self.groups.iter().filter(|group| !is_known(group)).cloned().collect()
    }

    /// `look`: None if it can't be read, and stays as it was.
    pub fn set_look(&mut self, of: &GroupRow, look: Option<(String, Option<Picture>)>) {
        let known = self.looks.entry(of.id.clone()).or_default();
        // An older one took longer.
        if known.version > of.version() {
            return;
        }
        known.version = of.version();
        if let Some((name, picture)) = look {
            known.name = name;
            known.picture = picture;
        }
    }

    pub fn group_picture(&self, id: &str) -> Option<&Picture> {
        self.looks.get(id)?.picture.as_ref()
    }

    /// Its name, or who else is in it.
    pub fn group_title(&self, group: &GroupRow, language: Language) -> String {
        const MOST: usize = 3;
        if let Some(look) = self.looks.get(&group.id).filter(|look| !look.name.is_empty()) {
            return look.name.clone();
        }
        let others = group.members.iter().filter(|member| member.id != self.me);
        let others: Vec<&str> = others.map(|member| self.name(member.id)).collect();
        match others.len() {
            0 => language.text("groups.title.justYou", &[]),
            1..=MOST => others.join(", "),
            count => {
                let names = others[..MOST].join(", ");
                let more = (count - MOST) as u64;
                language.plural_text("groups.title.andMore", more, &[("names", &names)])
            }
        }
    }

    fn setting(&self, route: &Route) -> Setting {
        let key = requests::called(route).map(|(kind, target)| (kind.to_owned(), target));
        key.and_then(|key| self.settings.get(&key)).copied().unwrap_or_default()
    }

    /// `now`: in seconds.
    pub fn is_muted(&self, route: &Route, now: i64) -> bool {
        self.setting(route).is_muted(now)
    }

    /// None while it isn't muted, or until it's taken back.
    pub fn muted_until(&self, route: &Route) -> Option<i64> {
        self.setting(route).mute_until
    }

    /// When the next mute runs out by itself, and the list's another.
    pub fn next_unmuted(&self, now: i64) -> Option<i64> {
        let muted = self.settings.values().filter(|setting| setting.is_muted(now));
        muted.filter_map(|setting| setting.mute_until).min()
    }

    fn unread_from(&self, person: i64) -> u64 {
        let rows = self.unread.iter().filter(|row| row.from_user_id == person);
        rows.map(|row| row.count).sum()
    }

    /// The list: those that are pinned as they were pinned, then the latest first. Of the people, only friends and
    /// those that something was written with, and who's open.
    pub fn conversations(&self, now: i64) -> Vec<Conversation> {
        let is_listed = |person: &&Person| {
            person.last_timestamp.is_some()
                || self.friends.friends.contains(&person.id)
                || self.open == Some(Route::Direct(person.id))
        };
        let groups = self
            .groups
            .iter()
            .map(|it| (it.last_timestamp.unwrap_or(0), Route::Group(it.id.clone()), it.unread));
        let bots = self
            .bots
            .iter()
            .map(|it| (it.last_timestamp.unwrap_or(0), Route::Bot(it.id), it.unread));
        let people = self.people.iter().filter(is_listed).map(|it| {
            (it.last_timestamp.unwrap_or(0), Route::Direct(it.id), self.unread_from(it.id))
        });
        // In the server's order where they're as old, and people last.
        let mut all: Vec<_> = groups.chain(bots).chain(people).collect();
        all.sort_by_key(|(at, ..)| Reverse(*at));
        let mut all: Vec<_> = all
            .into_iter()
            .map(|(_, route, unread)| (self.setting(&route), route, unread))
            .collect();
        all.sort_by_key(|(setting, ..)| setting.pinned_at.unwrap_or(i64::MAX));
        let line = |(setting, route, unread): (Setting, Route, u64)| Conversation {
            is_open: self.open.as_ref() == Some(&route),
            is_read: self.reads() == Some(&route),
            is_pinned: setting.pinned_at.is_some(),
            is_muted: setting.is_muted(now),
            route,
            unread,
        };
        all.into_iter().map(line).collect()
    }

    /// The people and groups that a message can be sent on to, the latest first: nobody who's blocked, or whose account's
    /// gone.
    pub fn destinations(&self) -> Vec<Route> {
        let is_there = |person: &&Person| {
            let is_listed =
                person.last_timestamp.is_some() || self.friends.friends.contains(&person.id);
            let is_gone = self.profile(person.id).is_some_and(|it| it.deleted_at.is_some());
            is_listed && person.id != self.me && !is_gone && !self.is_blocked(person.id)
        };
        let people = self.people.iter().filter(is_there);
        let people = people.map(|it| (it.last_timestamp, Route::Direct(it.id)));
        let groups = self.groups.iter();
        let groups = groups.map(|it| (it.last_timestamp, Route::Group(it.id.clone())));
        let mut all: Vec<_> = people.chain(groups).collect();
        all.sort_by_key(|(at, _)| Reverse(at.unwrap_or(0)));
        all.into_iter().map(|(_, route)| route).collect()
    }

    /// Each chat with something new that isn't muted, the newest first.
    pub fn unread_chats(&self, now: i64) -> Vec<Unread> {
        let people = self.unread.iter().map(|row| {
            (Route::Direct(row.from_user_id), Some(row.from_user_id), row.count, row.last_timestamp)
        });
        let groups = self.groups.iter().map(|it| {
            let route = Route::Group(it.id.clone());
            (route, it.last_unread_sender_id, it.unread, it.last_unread_timestamp)
        });
        let bots = self.bots.iter().map(|it| {
            (Route::Bot(it.id), it.last_unread_sender_id, it.unread, it.last_unread_timestamp)
        });
        let all = people.chain(groups).chain(bots);
        let all = all.filter(|(route, _, count, _)| *count > 0 && !self.is_muted(route, now));
        let mut all: Vec<_> = all
            .filter_map(|(route, from, count, at)| {
                Some(Unread { route, from: from?, count, at: at.unwrap_or(0) })
            })
            .collect();
        all.sort_by_key(|unread| Reverse(unread.at));
        all
    }

    /// Whether anything waits for them: something unread that isn't muted, or somebody who asked to be friends.
    pub fn has_news(&self, now: i64) -> bool {
        let is_new = |route: Route, count: u64| count > 0 && !self.is_muted(&route, now);
        !self.friends.incoming.is_empty()
            || self.unread.iter().any(|it| is_new(Route::Direct(it.from_user_id), it.count))
            || self.groups.iter().any(|it| is_new(Route::Group(it.id.clone()), it.unread))
            || self.bots.iter().any(|it| is_new(Route::Bot(it.id), it.unread))
    }

    /// Where somebody starts who was nowhere before: their latest conversation, if they have one.
    pub fn first(&self) -> Route {
        let latest = self.people.first().filter(|person| person.last_timestamp.is_some());
        latest.map_or(Route::Friends, |person| Route::Direct(person.id))
    }
}
