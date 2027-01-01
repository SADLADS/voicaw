//! What people may do in a guild (`server/permissions.js`, which decides; `client/src/utils/permissions.js`). Here it's only
//! to show what can be done, and to draw roles.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// What the server says yes to: `true`, or 1 where it's as its database has it.
pub(crate) fn yes<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    let said = Value::deserialize(from)?;
    Ok(said == true || said.as_i64().is_some_and(|said| said != 0))
}

/// Any number of them, as the server sends them.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Permissions(pub u32);

macro_rules! permissions {
    ($($name:ident = $bit:literal,)*) => {
        impl Permissions {
            $(pub const $name: Self = Self(1 << $bit);)*

            /// By the names their words go by: `guildAdmin.permissions.<name>.label` and `.description`.
            pub const NAMED: &[(&'static str, Self)] = &[$((stringify!($name), Self::$name),)*];
        }
    };
}

permissions! {
    VIEW_CHANNEL = 0,
    SEND_MESSAGES = 1,
    ADD_REACTIONS = 2,
    MANAGE_MESSAGES = 3,
    MANAGE_CHANNELS = 4,
    MANAGE_ROLES = 5,
    MANAGE_GUILD = 6,
    CREATE_INVITE = 7,
    KICK_MEMBERS = 8,
    BAN_MEMBERS = 9,
    ADMINISTRATOR = 10,
    MANAGE_EMOJIS = 11,
    CONNECT = 12,
    SPEAK = 13,
    MENTION_EVERYONE = 14,
    PIN_MESSAGES = 15,
    MANAGE_WEBHOOKS = 16,
    VIEW_AUDIT_LOG = 17,
    EDIT_TASKS = 18,
    STREAM = 19,
    CREATE_DOCUMENTS = 20,
    CREATE_THREADS = 21,
    SEND_MESSAGES_IN_THREADS = 22,
    QUEUE_VIDEOS = 23,
    MANAGE_QUEUE = 24,
    CONTROL_PLAYBACK = 25,
    LISTEN = 26,
    CREATE_EVENTS = 27,
    MANAGE_EVENTS = 28,
    MANAGE_LEVELS = 29,
    USE_SOUNDBOARD = 30,
}

impl Permissions {
    /// What everybody may in a new guild.
    pub const EVERYONE: Self = Self::of(&[
        Self::VIEW_CHANNEL,
        Self::SEND_MESSAGES,
        Self::ADD_REACTIONS,
        Self::CREATE_INVITE,
        Self::CONNECT,
        Self::SPEAK,
        Self::EDIT_TASKS,
        Self::STREAM,
        Self::CREATE_DOCUMENTS,
        Self::CREATE_THREADS,
        Self::SEND_MESSAGES_IN_THREADS,
        Self::QUEUE_VIDEOS,
        Self::CONTROL_PLAYBACK,
        Self::LISTEN,
        Self::CREATE_EVENTS,
        Self::USE_SOUNDBOARD,
    ]);

    pub const fn of(all: &[Self]) -> Self {
        let (mut bits, mut at) = (0, 0);
        while at < all.len() {
            bits |= all[at].0;
            at += 1;
        }
        Self(bits)
    }

    pub const fn has(self, wanted: Self) -> bool {
        self.0 & wanted.0 == wanted.0
    }

    /// These and `other`, or these without it.
    pub const fn with(self, other: Self, is_on: bool) -> Self {
        Self(if is_on { self.0 | other.0 } else { self.0 & !other.0 })
    }

    pub fn name(self) -> Option<&'static str> {
        Self::NAMED.iter().find(|(_, one)| *one == self).map(|(name, _)| *name)
    }

    /// In a thread, from those in its channel: writing there is a permission of its own.
    pub const fn in_thread(self) -> Self {
        let writes = self.has(Self::SEND_MESSAGES_IN_THREADS);
        let rest = self.0 & !Self::SEND_MESSAGES.0;
        Self(if writes { rest | Self::SEND_MESSAGES.0 } else { rest })
    }
}

/// As the role editor lists them, under `guildAdmin.permissionGroups.<name>`.
pub const GROUPS: &[(&str, &[Permissions])] = {
    type P = Permissions;
    &[
        (
            "general",
            &[
                P::VIEW_CHANNEL,
                P::MANAGE_CHANNELS,
                P::MANAGE_ROLES,
                P::MANAGE_GUILD,
                P::MANAGE_EMOJIS,
                P::MANAGE_WEBHOOKS,
                P::VIEW_AUDIT_LOG,
            ],
        ),
        ("membership", &[P::CREATE_INVITE, P::KICK_MEMBERS, P::BAN_MEMBERS, P::MANAGE_LEVELS]),
        (
            "text",
            &[
                P::SEND_MESSAGES,
                P::ADD_REACTIONS,
                P::MANAGE_MESSAGES,
                P::PIN_MESSAGES,
                P::CREATE_THREADS,
                P::SEND_MESSAGES_IN_THREADS,
                P::MENTION_EVERYONE,
            ],
        ),
        (
            "voice",
            &[
                P::CONNECT,
                P::SPEAK,
                P::LISTEN,
                P::STREAM,
                P::USE_SOUNDBOARD,
                P::QUEUE_VIDEOS,
                P::MANAGE_QUEUE,
                P::CONTROL_PLAYBACK,
            ],
        ),
        ("list", &[P::EDIT_TASKS]),
        ("doc", &[P::CREATE_DOCUMENTS]),
        ("events", &[P::CREATE_EVENTS, P::MANAGE_EVENTS]),
        ("advanced", &[P::ADMINISTRATOR]),
    ]
};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelType {
    Text,
    Voice,
    List,
    Doc,
    Category,
}

impl ChannelType {
    /// What can be different in one channel, with the name of its words there:
    /// `guildAdmin.channelPermissions.items.<name>`.
    pub fn permissions(self) -> Vec<(Permissions, &'static str)> {
        type P = Permissions;
        let items: &[_] = match self {
            Self::Text => &[
                (P::VIEW_CHANNEL, "viewChannel"),
                (P::SEND_MESSAGES, "sendMessages"),
                (P::ADD_REACTIONS, "addReactions"),
                (P::MANAGE_MESSAGES, "manageMessages"),
                (P::PIN_MESSAGES, "pinMessages"),
                (P::CREATE_THREADS, "createThreads"),
                (P::SEND_MESSAGES_IN_THREADS, "sendMessagesInThreads"),
            ],
            Self::Voice => &[
                (P::VIEW_CHANNEL, "viewChannel"),
                (P::SEND_MESSAGES, "sendMessages"),
                (P::ADD_REACTIONS, "addReactions"),
                (P::MANAGE_MESSAGES, "manageMessages"),
                (P::PIN_MESSAGES, "pinMessages"),
                (P::CONNECT, "connect"),
                (P::SPEAK, "speak"),
                (P::LISTEN, "listen"),
                (P::STREAM, "video"),
                (P::USE_SOUNDBOARD, "useSoundboard"),
                (P::QUEUE_VIDEOS, "queueVideos"),
                (P::MANAGE_QUEUE, "manageQueue"),
                (P::CONTROL_PLAYBACK, "controlPlayback"),
                (P::CREATE_EVENTS, "createEvents"),
                (P::MANAGE_EVENTS, "manageEvents"),
            ],
            Self::List => &[
                (P::VIEW_CHANNEL, "viewChannel"),
                (P::EDIT_TASKS, "editTasks"),
                (P::SEND_MESSAGES, "commentOnTasks"),
                (P::MANAGE_MESSAGES, "manageComments"),
            ],
            Self::Doc => &[
                (P::VIEW_CHANNEL, "viewChannel"),
                (P::CREATE_DOCUMENTS, "createDocuments"),
                (P::SEND_MESSAGES, "replyToDocuments"),
                (P::ADD_REACTIONS, "addReactions"),
                (P::MANAGE_MESSAGES, "manageDocuments"),
            ],
            // Copied to channels of every type, so it has them all, as the first of those calls them.
            Self::Category => {
                let mut all: Vec<(P, &str)> = Vec::new();
                for item in
                    [Self::Text, Self::Voice, Self::List, Self::Doc].map(Self::permissions).concat()
                {
                    if all.iter().all(|(one, _)| *one != item.0) {
                        all.push(item);
                    }
                }
                return all;
            }
        };
        items.to_vec()
    }
}

/// For whom something's different.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "target_type", content = "target_id", rename_all = "lowercase")]
pub enum Target {
    Role(i64),
    Member(i64),
}

/// What's said of one permission there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    Deny,
    /// As it is without.
    Inherit,
    Allow,
}

/// For whom a channel's different, and how.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Override {
    #[serde(flatten)]
    pub target: Target,
    pub allow: Permissions,
    pub deny: Permissions,
}

impl Override {
    /// It says nothing.
    pub fn none(target: Target) -> Self {
        Self { target, allow: Permissions::default(), deny: Permissions::default() }
    }

    pub fn says(&self, of: Permissions) -> Says {
        match (self.deny.has(of), self.allow.has(of)) {
            (true, _) => Says::Deny,
            (false, true) => Says::Allow,
            (false, false) => Says::Inherit,
        }
    }

    pub fn saying(mut self, of: Permissions, says: Says) -> Self {
        for (which, is_on) in
            [(&mut self.allow, says == Says::Allow), (&mut self.deny, says == Says::Deny)]
        {
            which.0 = if is_on { which.0 | of.0 } else { which.0 & !of.0 };
        }
        self
    }
}

/// Whether two channels are different for the same ones in the same way: one's in step with its category then.
pub fn are_same(one: &[Override], other: &[Override]) -> bool {
    let real = |all: &[Override]| -> Vec<Override> {
        let says = |one: &&Override| (one.allow, one.deny) != Default::default();
        all.iter().filter(says).cloned().collect()
    };
    let (one, other) = (real(one), real(other));
    one.len() == other.len() && one.iter().all(|it| other.contains(it))
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Role {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    pub position: i64,
    /// 0xRRGGBB. None for the usual one.
    pub color: Option<u32>,
    #[serde(default)]
    pub permissions: Permissions,
    #[serde(default, deserialize_with = "yes")]
    pub is_everyone: bool,
    /// By anybody.
    #[serde(default, deserialize_with = "yes")]
    pub mentionable: bool,
    /// Those who have it are listed by themselves.
    #[serde(default, deserialize_with = "yes")]
    pub hoist: bool,
    /// The bot whose own it is: it stays with that.
    #[serde(default)]
    pub bot_id: Option<i64>,
}

/// Somebody's roles, of the guild's (the highest first).
pub fn roles_of<'a>(roles: &'a [Role], ids: &[i64]) -> impl Iterator<Item = &'a Role> {
    roles.iter().filter(move |role| !role.is_everyone && ids.contains(&role.id))
}

/// Their name's colour: that of the highest role that has one.
pub fn colour_of(roles: &[Role], ids: &[i64]) -> Option<u32> {
    roles_of(roles, ids).find_map(|role| role.color)
}

/// How high they are. The owner's above everybody.
pub fn rank_of(roles: &[Role], ids: &[i64], is_owner: bool) -> i64 {
    if is_owner {
        i64::MAX
    } else {
        roles_of(roles, ids).map(|role| role.position).max().unwrap_or(0).max(0)
    }
}

/// Colours to pick from, for roles and events.
pub const SWATCHES: [u32; 20] = [
    0x1a_bc_9c, 0x2e_cc_71, 0x34_98_db, 0x9b_59_b6, 0xe9_1e_63, 0xf1_c4_0f, 0xe6_7e_22, 0xe7_4c_3c,
    0x95_a5_a6, 0x60_7d_8b, 0x11_80_6a, 0x1f_8b_4c, 0x20_66_94, 0x71_36_8a, 0xad_14_57, 0xc2_7c_0e,
    0xa8_43_00, 0x99_2d_22, 0x97_9c_9f, 0x54_6e_7a,
];

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn as_todays_app_has_them() {
        // Made by vectors/permissions.mjs.
        let today = include_str!("../../vectors/data/permissions.json");
        let today: Value = serde_json::from_str(today).unwrap();
        let named = Permissions::NAMED.iter().map(|(name, bit)| ((*name).to_owned(), json!(bit)));
        assert_eq!(Value::Object(named.collect()), today["bits"]);
        assert_eq!(json!(Permissions::EVERYONE), today["everyone"]);
        let name = |one: &Permissions| one.name().unwrap();
        let groups = GROUPS.iter().map(|(key, items)| {
            json!({ "key": key, "items": items.iter().map(name).collect::<Vec<_>>() })
        });
        assert_eq!(Value::Array(groups.collect()), today["groups"]);
        for (channel, items) in today["channels"].as_object().unwrap() {
            let channel = ChannelType::deserialize(Value::from(channel.as_str())).unwrap();
            let ours = channel.permissions();
            assert_eq!(
                &json!(ours.iter().map(|(one, key)| (name(one), key)).collect::<Vec<_>>()),
                items
            );
        }
        assert_eq!(json!(SWATCHES), today["swatches"]);
        for pair in today["threads"].as_array().unwrap() {
            let [from, to]: [Permissions; 2] = Deserialize::deserialize(pair).unwrap();
            assert_eq!(from.in_thread(), to);
        }

        let roles: Vec<Role> = Deserialize::deserialize(&today["roles"]).unwrap();
        for member in today["members"].as_array().unwrap() {
            let ids: Vec<i64> = Deserialize::deserialize(&member["ids"]).unwrap();
            let theirs: Vec<_> = roles_of(&roles, &ids).map(|role| role.id).collect();
            assert_eq!(json!(theirs), member["roles"]);
            let colour = colour_of(&roles, &ids).map(|colour| format!("#{colour:06x}"));
            assert_eq!(json!(colour), member["color"]);
            assert_eq!(json!(rank_of(&roles, &ids, false)), member["rank"]);
            assert!(rank_of(&roles, &ids, true) > 1000);
        }
        for case in today["overrides"].as_array().unwrap() {
            let [a, b]: [Vec<Override>; 2] =
                [&case["a"], &case["b"]].map(|it| Deserialize::deserialize(it).unwrap());
            assert_eq!(json!(are_same(&a, &b)), case["same"]);
        }
    }
}
