//! What can be done with a guild or a folder of them, by a right click on it on the rail (`guild/GuildMenu.jsx`,
//! `FolderMenu.jsx`).

use gpui::{App, AppContext, ClipboardItem, Pixels, Point, Window};
use voicaw_client::guilds::rail::{Folder, Item as Row};
use voicaw_client::guilds::{
    Level, Muted, ask_guild, leave_guild, mark_read, mute_guild, set_guild_level, unmute_guild,
};
use voicaw_client::i18n::Values;
use voicaw_client::permissions::Permissions;

use crate::assets::icon;
use crate::clock::now;
use crate::conversation_menu::{Muting, mute_item};
use crate::dialog::{Question, ask};
use crate::guild_dialogs::{change_rail, closes_without, folder_settings, folder_there, invite_to};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Menu, Picked};
use crate::session::Sessions;

const LEVELS: [(Level, &str); 3] = [
    (Level::All, "guildAdmin.notifyLevels.all.label"),
    (Level::Mentions, "guildAdmin.notifyLevels.mentions.label"),
    (Level::None, "guildAdmin.notifyLevels.none.label"),
];

/// Marks all that's unread in these guilds as read. None if nothing is.
fn read_item(label: &'static str, guilds: &[i64], cx: &App) -> Option<Item> {
    let home = Home::of(cx)?;
    let unread = home.read(cx).guilds().unread().iter();
    let unread =
        unread.filter(|it| guilds.contains(&it.guild) && (it.count > 0 || it.mentions > 0));
    let channels: Vec<i64> = unread.map(|it| it.channel).collect();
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

fn mute(guild: i64, to: Muting, cx: &mut App) -> Picked {
    Home::ask_there(
        async move |server| match to {
            Some(seconds) => mute_guild(&server, guild, seconds).await,
            None => unmute_guild(&server, guild).await,
        },
        |home, said, cx| home.change_guilds(|it| it.take_mute(&said), cx),
        cx,
    )
}

fn set_level(guild: i64, level: Level, cx: &mut App) -> Picked {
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

/// `at`: where the pointer is. What they may do there may have to be asked for first.
pub(super) fn show_guild_menu(id: i64, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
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
    let there = home.read(cx).guilds();
    let (Some(guild), Some(layout)) = (there.guild(id).cloned(), there.layout(id)) else { return };
    let (may_invite, level) =
        (layout.my_permissions.has(Permissions::CREATE_INVITE), layout.my_level);
    let what = Muted::Guild(id);
    let muted = there.has_own_mute(what, now() / 1000).then(|| there.muted_until(what));
    let is_owner = guild.owner == home.read(cx).directory().me();

    let mut all: Vec<Entry> = Vec::new();
    if let Some(read) = read_item("guildAdmin.categoryMenu.markAsRead", &[id], cx) {
        all.extend([read.into(), Entry::Line]);
    }
    if may_invite {
        let (invite, guild) = (Item::new(cx.t("guildAdmin.guildMenu.invite")), guild.clone());
        let invite = invite.icon(icon::USER_PLUS);
        all.push(invite.on_pick(move |window, cx| invite_to(&guild, window, cx)).into());
    }
    let labels = ("guildAdmin.guildMenu.mute", "guildAdmin.guildMenu.unmute");
    all.push(mute_item(labels, muted, move |to, cx| mute(id, to, cx), cx).into());
    let hint = LEVELS.iter().find(|(one, _)| *one == level).map(|(_, key)| cx.t(key));
    let levels = LEVELS.map(|(one, key)| {
        let item = Item::new(cx.t(key)).chosen(one == level);
        Entry::from(item.on_pick_waiting(move |_, _, cx| set_level(id, one, cx)))
    });
    let told = Item::new(cx.t("guildAdmin.guildMenu.notifications")).icon(icon::BELL);
    all.push(told.hint(hint.unwrap_or_default()).submenu(levels).into());
    let link = Item::new(cx.t("guildAdmin.guildMenu.copyLink")).icon(icon::LINK);
    let link = link.on_pick(move |_, cx| {
        let link = Sessions::of(cx).read(cx).server().map(|it| it.place().guild_link(id));
        link.into_iter().for_each(|it| cx.write_to_clipboard(ClipboardItem::new_string(it)));
    });
    let copy = Item::new(cx.t("common.copyId.guild")).icon(icon::ID_CARD);
    let copy =
        copy.on_pick(move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(id.to_string())));
    all.extend([link.into(), copy.into()]);
    if !is_owner {
        let name = guild.name.clone();
        let leave = Item::new(cx.t("guildAdmin.guildMenu.leave"));
        let leave = leave.icon(icon::RIGHT_FROM_BRACKET).danger();
        let leave = leave.on_pick(move |window, cx| ask_to_leave(id, &name, window, cx));
        all.extend([Entry::Line, leave.into()]);
    }
    show(guild.name, at, all, move |home| home.guilds().guild(id).is_some(), window, cx);
}

pub(super) fn show_folder_menu(
    folder: &Folder,
    name: String,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut all: Vec<Entry> = Vec::new();
    if let Some(read) = read_item("app.sidebar.folder.markAsRead", &folder.guilds, cx) {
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
