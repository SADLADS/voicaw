//! What can be done with a guild, a folder of them, a channel or a category, by a right click on it (`guild/GuildMenu.jsx`,
//! `FolderMenu.jsx`, `ChannelMenu.jsx`, `CategoryMenu.jsx`), and with the guild that's open, under its name (`GuildSidebar.jsx`).

use gpui::{
    App, AppContext, Bounds, ClipboardItem, Entity, Pixels, Point, SharedString, Window, px,
};
use voicaw_client::guilds::rail::{Folder, Item as Row};
use voicaw_client::guilds::{
    Category, Channel, Guild, Level, Muted, Unread, ask_guild, delete_category, delete_channel,
    leave_guild, mark_read, set_channel_level, set_guild_level, set_mute,
};
use voicaw_client::i18n::Values;
use voicaw_client::permissions::{ChannelType, Permissions};
use voicaw_client::server::Place;

use crate::assets::icon;
use crate::channel_dialogs::{category_settings, copy_of, edit_channel, new_channel};
use crate::channels::toggle;
use crate::clock::now;
use crate::conversation_menu::{Muting, mute_entries, mute_item};
use crate::dialog::{Question, ask};
use crate::guild_dialogs::{
    change_rail, closes_without, folder_settings, folder_there, invite_to, notification_settings,
};
use crate::guild_settings;
use crate::home::Home;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Menu, Picked};
use crate::session::Sessions;

pub const LEVELS: [(Level, &str); 3] = [
    (Level::All, "guildAdmin.notifyLevels.all.label"),
    (Level::Mentions, "guildAdmin.notifyLevels.mentions.label"),
    (Level::None, "guildAdmin.notifyLevels.none.label"),
];

/// Marks what's unread there as read. None if nothing is.
fn read_item(
    label: &'static str,
    is_there: impl Fn(&Unread) -> bool,
    cx: &mut App,
) -> Option<Item> {
    let home = Home::of(cx)?;
    let channels: Vec<i64> = {
        let there = home.read(cx).guilds();
        let unread = there.unread().iter();
        let unread = unread.filter(|it| is_there(it) && (it.count > 0 || it.mentions > 0));
        unread.map(|it| it.channel).collect()
    };
    if channels.is_empty() {
        return None;
    }
    let read = move |cx: &mut App| {
        let (there, here) = (channels.clone(), channels.clone());
        Home::ask_there(
            async move |server| mark_read(&server, &there).await,
            move |home, (), cx| {
                home.change_guilds(|it| here.into_iter().for_each(|one| it.read(one)), cx);
            },
            cx,
        )
    };
    let item = Item::new(cx.t(label)).icon(icon::CHECK_DOUBLE);
    Some(item.on_pick_waiting(move |_, _, cx| read(cx)))
}

/// `guild`: the one it's in.
fn mute(guild: i64, what: Muted, to: Muting, cx: &mut App) -> Picked {
    Home::ask_there(
        async move |server| set_mute(&server, guild, what, to).await,
        |home, said, cx| home.change_guilds(|it| it.take_mute(&said), cx),
        cx,
    )
}

/// Mutes it or not any more, by whether it is itself.
fn mute_entry(
    guild: i64,
    what: Muted,
    labels: (&'static str, &'static str),
    cx: &mut App,
) -> Option<Item> {
    let home = Home::of(cx)?;
    let there = home.read(cx).guilds();
    let muted = there.has_own_mute(what, now() / 1000).then(|| there.muted_until(what));
    Some(mute_item(labels, muted, move |to, cx| mute(guild, what, to, cx), cx))
}

pub fn set_level(guild: i64, level: Level, cx: &mut App) -> Picked {
    Home::ask_there(
        async move |server| set_guild_level(&server, guild, level).await,
        |home, said, cx| home.put_guild(&said, cx),
        cx,
    )
}

fn ask_to_leave(guild: i64, name: &str, window: &mut Window, cx: &mut App) {
    let name: &Values = &[("name", &name)];
    let question = Question::new(
        cx.t_with("app.sidebar.leaveGuild.title", name),
        cx.t_with("app.sidebar.leaveGuild.message", name),
        cx.t("app.sidebar.leaveGuild.confirm"),
    );
    let leave = move |_: &mut Window, cx: &mut App| {
        Home::ask_there(
            async move |server| leave_guild(&server, guild).await,
            move |home, (), cx| home.left_guild(guild, cx),
            cx,
        )
    };
    ask(question, leave, window, cx);
}

/// Until it's picked from, or what it's about isn't there any more.
fn show(
    label: String,
    at: Point<Pixels>,
    entries: Vec<Entry>,
    is_there: impl Fn(&Home) -> bool + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(home) = Home::of(cx) else { return };
    let menu = cx.new(|cx| {
        closes_without(&home, is_there, cx);
        Menu::new(label.into(), menu::at(at), entries, window, cx)
    });
    menu::show(menu, window, cx);
}

fn level_name(level: Level, cx: &App) -> SharedString {
    let name = LEVELS.iter().find(|(one, _)| *one == level);
    name.map(|(_, key)| cx.t(key)).unwrap_or_default()
}

fn copy_link(link: impl FnOnce(&Place) -> String, cx: &mut App) {
    if let Some(link) = Sessions::of(cx).read(cx).server().map(|server| link(server.place())) {
        cx.write_to_clipboard(ClipboardItem::new_string(link));
    }
}

pub fn copy_id(label: &'static str, id: i64, cx: &App) -> Item {
    let copy = Item::new(cx.t(label)).icon(icon::ID_CARD);
    copy.on_pick(move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(id.to_string())))
}

/// `at`: where the pointer is. What they may do there may have to be asked for first.
pub fn show_guild_menu(id: i64, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    if home.read(cx).guilds().layout(id).is_some() {
        return guild_menu(id, at, window, cx);
    }
    let asked = Home::ask_there(
        async move |server| ask_guild(&server, id).await,
        |home, said, cx| home.put_guild(&said, cx),
        cx,
    );
    let shown = window.spawn(cx, async move |cx| {
        if asked.await.is_ok() {
            let _ = cx.update(|window, cx| guild_menu(id, at, window, cx));
        }
    });
    shown.detach();
}

fn guild_menu(id: i64, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    let known = {
        let there = home.read(cx).guilds();
        let layout = there.layout(id).map(|layout| (layout.my_permissions, layout.my_level));
        there.guild(id).cloned().zip(layout)
    };
    let Some((guild, (mine, level))) = known else { return };
    let is_owner = guild.owner == home.read(cx).directory().me();

    let mut all: Vec<Entry> = Vec::new();
    if let Some(read) = read_item("guildAdmin.categoryMenu.markAsRead", |it| it.guild == id, cx) {
        all.extend([read.into(), Entry::Line]);
    }
    if mine.has(Permissions::CREATE_INVITE) {
        let (invite, guild) = (Item::new(cx.t("guildAdmin.guildMenu.invite")), guild.clone());
        let invite = invite.icon(icon::USER_PLUS);
        all.push(invite.on_pick(move |window, cx| invite_to(&guild, window, cx)).into());
    }
    let labels = ("guildAdmin.guildMenu.mute", "guildAdmin.guildMenu.unmute");
    all.extend(mute_entry(id, Muted::Guild(id), labels, cx).map(Entry::from));
    let hint = level_name(level, cx);
    let levels = LEVELS.map(|(one, key)| {
        let item = Item::new(cx.t(key)).chosen(one == level);
        Entry::from(item.on_pick_waiting(move |_, _, cx| set_level(id, one, cx)))
    });
    let told = Item::new(cx.t("guildAdmin.guildMenu.notifications")).icon(icon::BELL);
    all.push(told.hint(hint).submenu(levels).into());
    all.extend(settings_item("guildAdmin.guildMenu.settings", id, mine, cx));
    let link = Item::new(cx.t("guildAdmin.guildMenu.copyLink")).icon(icon::LINK);
    let link = link.on_pick(move |_, cx| copy_link(|place| place.guild_link(id), cx));
    all.extend([link.into(), copy_id("common.copyId.guild", id, cx).into()]);
    if !is_owner {
        let name = guild.name.clone();
        let leave = Item::new(cx.t("guildAdmin.guildMenu.leave"));
        let leave = leave.icon(icon::RIGHT_FROM_BRACKET).danger();
        let leave = leave.on_pick(move |window, cx| ask_to_leave(id, &name, window, cx));
        all.extend([Entry::Line, leave.into()]);
    }
    show(guild.name, at, all, move |home| home.guilds().guild(id).is_some(), window, cx);
}

pub fn show_folder_menu(
    folder: &Folder,
    name: String,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut all: Vec<Entry> = Vec::new();
    if let Some(read) =
        read_item("app.sidebar.folder.markAsRead", |it| folder.guilds.contains(&it.guild), cx)
    {
        all.extend([read.into(), Entry::Line]);
    }
    let (id, folder) = (folder.id, folder.clone());
    let settings = Item::new(cx.t("app.sidebar.folder.settings")).icon(icon::GEAR);
    let settings = settings.on_pick(move |window, cx| folder_settings(&folder, window, cx));
    let ungroup = Item::new(cx.t("app.sidebar.folder.ungroup")).icon(icon::FOLDER_OPEN);
    let ungroup = ungroup.on_pick(move |_, cx| {
        change_rail(cx, |items| {
            let apart = |item| match item {
                Row::Folder(folder) if folder.id == id => {
                    folder.guilds.into_iter().map(Row::Guild).collect()
                }
                item => vec![item],
            };
            items.into_iter().flat_map(apart).collect()
        });
    });
    all.extend([settings.into(), ungroup.into()]);
    show(name, at, all, move |home| folder_there(home, id), window, cx);
}

fn channel_there(home: &Home, guild: i64, channel: i64) -> bool {
    home.guilds().layout(guild).is_some_and(|layout| layout.channel(channel).is_some())
}

/// A channel's own level, or the guild's.
fn level_item(guild: i64, channel: i64, cx: &mut App) -> Option<Item> {
    let home = Home::of(cx)?;
    let (own, of_guild) = {
        let there = home.read(cx).guilds();
        (there.level(channel), there.layout(guild)?.my_level)
    };
    let change = move |level: Option<Level>, cx: &mut App| {
        Home::ask_there(
            async move |server| set_channel_level(&server, channel, level).await,
            |home, said, cx| home.change_guilds(|it| it.take_level(&said), cx),
            cx,
        )
    };
    let one = |item: Item, level: Option<Level>| {
        Entry::from(item.chosen(own == level).on_pick_waiting(move |_, _, cx| change(level, cx)))
    };
    let usual = Item::new(cx.t("guildAdmin.channelMenu.useGuildDefault"));
    let usual = one(usual.hint(level_name(of_guild, cx)), None);
    let levels = LEVELS.map(|(level, key)| one(Item::new(cx.t(key)), Some(level)));
    let hint = match own {
        Some(level) => level_name(level, cx),
        None => cx.t("guildAdmin.channelMenu.guildDefault"),
    };
    let item = Item::new(cx.t("guildAdmin.guildMenu.notifications")).icon(icon::BELL).hint(hint);
    Some(item.submenu([usual].into_iter().chain(levels)))
}

pub fn show_channel_menu(
    guild: i64,
    channel: &Channel,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(home) = Home::of(cx) else { return };
    let id = channel.id;
    let mut all: Vec<Entry> = Vec::new();
    if has_messages(channel) {
        if let Some(read) =
            read_item("guildAdmin.categoryMenu.markAsRead", |it| it.channel == id, cx)
        {
            all.extend([read.into(), Entry::Line]);
        }
        let what = Muted::Channel(id);
        let by_category = {
            let (there, at) = (home.read(cx).guilds(), now() / 1000);
            there.is_muted(what, at) && !there.has_own_mute(what, at)
        };
        let labels = ("guildAdmin.channelMenu.mute", "guildAdmin.channelMenu.unmute");
        let mute = mute_entry(guild, what, labels, cx).map(|mute| match by_category {
            true => mute.hint(cx.t("guildAdmin.channelMenu.categoryMuted")),
            false => mute,
        });
        all.extend(mute.map(Entry::from));
        all.extend(level_item(guild, id, cx).map(Entry::from));
        all.push(Entry::Line);
    }
    let link = Item::new(cx.t("guildAdmin.guildMenu.copyLink")).icon(icon::LINK);
    let link = link.on_pick(move |_, cx| copy_link(|place| place.channel_link(guild, id), cx));
    all.extend([link.into(), copy_id("common.copyId.channel", id, cx).into()]);
    let may_manage = may_manage(&home, guild, cx);
    if may_manage || channel.may_change_webhooks() {
        let (edit, of) = (Item::new(cx.t("guildAdmin.channelMenu.edit")), channel.clone());
        let edit = edit.icon(icon::GEAR);
        let edit = edit.on_pick(move |window, cx| edit_channel(guild, &of, window, cx));
        all.extend([Entry::Line, edit.into()]);
    }
    if may_manage {
        let (copy, of) = (Item::new(cx.t("guildAdmin.cloneChannel.submit")), channel.clone());
        let copy = copy.icon(icon::CLONE);
        let copy = copy.on_pick(move |window, cx| copy_of(guild, &of, window, cx));
        let delete = Item::new(cx.t("guildAdmin.channelMenu.delete")).icon(icon::TRASH).danger();
        let (name, kind) = (channel.name.clone(), channel.kind);
        let delete = delete.on_pick(move |window, cx| {
            let name: &Values = &[("name", &name)];
            let message = match kind {
                ChannelType::List => "guilds.sidebar.deleteChannel.messageList",
                ChannelType::Doc => "guilds.sidebar.deleteChannel.messageDoc",
                _ => "guilds.sidebar.deleteChannel.messageText",
            };
            let question = Question::new(
                cx.t_with("guilds.sidebar.deleteChannel.title", name),
                cx.t_with(message, name),
                cx.t("guilds.sidebar.deleteChannel.confirm"),
            );
            // What's there now comes by itself.
            let delete = move |_: &mut Window, cx: &mut App| {
                Home::ask_there(
                    async move |server| delete_channel(&server, guild, id).await,
                    |_, (), _| {},
                    cx,
                )
            };
            ask(question.ready(), delete, window, cx);
        });
        all.extend([copy.into(), delete.into()]);
    }
    let label = format!("#{}", channel.name);
    show(label, at, all, move |home| channel_there(home, guild, id), window, cx);
}

/// To mute a channel or not any more, under the bell in its header, which is at `bell` (`guild/ChannelMuteMenu.jsx`).
pub fn mute_menu(
    guild: i64,
    channel: &Channel,
    bell: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Menu>> {
    const WIDTH: Pixels = px(220.);
    let (home, id) = (Home::of(cx)?, channel.id);
    let what = Muted::Channel(id);
    let (muted, by_category) = {
        let (there, at) = (home.read(cx).guilds(), now() / 1000);
        let muted = there.has_own_mute(what, at).then(|| there.muted_until(what));
        (muted, there.is_muted(what, at))
    };
    let labels = ("guildAdmin.channelMenu.mute", "guildAdmin.channelMenu.unmute");
    let note = by_category.then(|| cx.t("guildAdmin.channelMenu.categoryMuted"));
    let change = move |to: Muting, cx: &mut App| mute(guild, what, to, cx);
    let entries = mute_entries(labels, muted, note, change, cx);
    let label = cx.t_with("guildAdmin.channelMenu.muteLabel", &[("name", &channel.name)]);
    Some(cx.new(|cx| {
        closes_without(&home, move |home| channel_there(home, guild, id), cx);
        Menu::new(label, bell, entries, window, cx).at_end(WIDTH)
    }))
}

/// What's written there can be unread.
fn has_messages(channel: &Channel) -> bool {
    matches!(channel.kind, ChannelType::Text | ChannelType::Voice | ChannelType::Doc)
}

/// Its channels, that is.
pub fn may_manage(home: &Entity<Home>, guild: i64, cx: &App) -> bool {
    let there = home.read(cx).guilds();
    there.layout(guild).is_some_and(|it| it.my_permissions.has(Permissions::MANAGE_CHANNELS))
}

pub fn show_category_menu(
    guild: i64,
    category: &Category,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(home) = Home::of(cx) else { return };
    let id = category.id;
    let inside: Vec<i64> = {
        let there = home.read(cx).guilds();
        let Some(layout) = there.layout(guild) else { return };
        let is_in = |it: &&Channel| it.category_id == Some(id) && has_messages(it);
        layout.channels.iter().filter(is_in).map(|channel| channel.id).collect()
    };
    let mut all: Vec<Entry> = Vec::new();
    let is_there = |it: &Unread| inside.contains(&it.channel);
    if let Some(read) = read_item("guildAdmin.categoryMenu.markAsRead", is_there, cx) {
        all.extend([read.into(), Entry::Line]);
    }
    let labels = ("guildAdmin.categoryMenu.mute", "guildAdmin.categoryMenu.unmute");
    all.extend(mute_entry(guild, Muted::Category(id), labels, cx).map(Entry::from));
    let (words, sign) = match cx.settings().closed_categories.contains(&id) {
        true => ("guildAdmin.categoryMenu.expand", icon::CHEVRON_RIGHT),
        false => ("guildAdmin.categoryMenu.collapse", icon::CHEVRON_DOWN),
    };
    let fold = Item::new(cx.t(words)).icon(sign).on_pick(move |_, cx| toggle(id, cx));
    all.extend([fold.into(), copy_id("common.copyId.category", id, cx).into()]);
    if may_manage(&home, guild, cx) {
        let (edit, of) = (Item::new(cx.t("guildAdmin.categoryMenu.edit")), category.clone());
        let edit = edit.icon(icon::GEAR);
        let edit = edit.on_pick(move |window, cx| category_settings(guild, Some(&of), window, cx));
        let make = Item::new(cx.t("guildAdmin.categoryMenu.createChannel")).icon(icon::PLUS);
        let make = make.on_pick(move |window, cx| new_channel(guild, Some(id), window, cx));
        let delete = Item::new(cx.t("guildAdmin.categoryMenu.delete")).icon(icon::TRASH).danger();
        let name = category.name.clone();
        let delete = delete.on_pick(move |window, cx| {
            let name: &Values = &[("name", &name)];
            let question = Question::new(
                cx.t_with("guilds.sidebar.deleteCategory.title", name),
                cx.t_with("guilds.sidebar.deleteCategory.message", name),
                cx.t("guilds.sidebar.deleteCategory.confirm"),
            );
            let delete = move |_: &mut Window, cx: &mut App| {
                Home::ask_there(
                    async move |server| delete_category(&server, guild, id).await,
                    |_, (), _| {},
                    cx,
                )
            };
            ask(question.ready(), delete, window, cx);
        });
        all.extend([Entry::Line, edit.into(), make.into(), delete.into()]);
    }
    let is_there = move |home: &Home| {
        let there = home.guilds();
        there.layout(guild).is_some_and(|layout| layout.categories.iter().any(|it| it.id == id))
    };
    show(category.name.clone(), at, all, is_there, window, cx);
}

fn invite_item(guild: &Guild, cx: &App) -> Item {
    let (invite, guild) = (Item::new(cx.t("guilds.sidebar.invitePeople")), guild.clone());
    invite.icon(icon::USER_PLUS).on_pick(move |window, cx| invite_to(&guild, window, cx))
}

/// Only if there's anything for them in it.
fn settings_item(words: &'static str, guild: i64, mine: Permissions, cx: &App) -> Option<Entry> {
    let settings = Item::new(cx.t(words)).icon(icon::GEAR);
    let settings = settings.on_pick(move |window, cx| guild_settings::open(guild, window, cx));
    guild_settings::may_open(mine).then(|| settings.into())
}

/// To make a channel, and a category.
fn make_items(guild: i64, cx: &App) -> [Entry; 2] {
    let channel = Item::new(cx.t("guilds.sidebar.createChannel")).icon(icon::PLUS);
    let channel = channel.on_pick(move |window, cx| new_channel(guild, None, window, cx));
    let category = Item::new(cx.t("guilds.sidebar.createCategory")).icon(icon::FOLDER_PLUS);
    let category = category.on_pick(move |window, cx| category_settings(guild, None, window, cx));
    [channel.into(), category.into()]
}

/// Of the room under a guild's channels. Nothing if there's nothing they may do.
pub fn show_list_menu(guild: &Guild, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    let id = guild.id;
    let may_invite = {
        let there = home.read(cx).guilds();
        there.layout(id).is_some_and(|it| it.my_permissions.has(Permissions::CREATE_INVITE))
    };
    let mut all: Vec<Entry> = Vec::new();
    if may_manage(&home, id, cx) {
        all.extend(make_items(id, cx));
    }
    if may_invite {
        all.push(invite_item(guild, cx).into());
    }
    if !all.is_empty() {
        let is_there = move |home: &Home| home.guilds().guild(id).is_some();
        show(guild.name.clone(), at, all, is_there, window, cx);
    }
}

/// Under its name, over its channels. `under`: where that is, as wide as the menu is.
pub fn head_menu(
    guild: &Guild,
    under: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Menu>> {
    let home = Home::of(cx)?;
    let (id, name) = (guild.id, guild.name.clone());
    let mine = home.read(cx).guilds().layout(id)?.my_permissions;
    let mut all: Vec<Entry> = Vec::new();
    if mine.has(Permissions::CREATE_INVITE) {
        all.push(invite_item(guild, cx).accent().into());
    }
    all.extend(settings_item("guilds.sidebar.guildSettings", id, mine, cx));
    if may_manage(&home, id, cx) {
        all.extend(make_items(id, cx));
    }
    let told = Item::new(cx.t("guilds.sidebar.notificationSettings")).icon(icon::BELL);
    all.push(told.on_pick(move |window, cx| notification_settings(id, window, cx)).into());
    if guild.owner != home.read(cx).directory().me() {
        let name = name.clone();
        let leave = Item::new(cx.t("guilds.sidebar.leaveGuild")).icon(icon::RIGHT_FROM_BRACKET);
        let leave = leave.danger().on_pick(move |window, cx| ask_to_leave(id, &name, window, cx));
        all.extend([Entry::Line, leave.into()]);
    }
    Some(cx.new(|cx| {
        closes_without(&home, move |home| home.guilds().guild(id).is_some(), cx);
        Menu::new(name.into(), under, all, window, cx).on_side(under.size.width)
    }))
}
