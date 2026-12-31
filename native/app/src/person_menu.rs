//! What can be done with somebody, by a right click on them (`personMenu.js`), and being friends with them.

use gpui::{App, ClipboardItem, Entity, Pixels, Point, SharedString, Window};
use voicaw_client::directory::{Kept, List, Relation, add_friend, message_bot, remove_friend};
use voicaw_client::guilds::{Deed, do_deed};
use voicaw_client::pages::Route;

use crate::assets::icon;
use crate::dialog::{Question, ask};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Picked};
use crate::pages::go;
use crate::safety;

/// Asks them to be friends, or says yes to them.
pub fn befriend(person: i64, cx: &mut App) -> Picked {
    Home::change_there(
        async move |server| add_friend(&server, person).await,
        |directory, (_, lists)| directory.take(List::Friends, &lists, Kept(false)),
        cx,
    )
}

/// Or says no to them, or takes back that they were asked.
pub fn unfriend(person: i64, cx: &mut App) -> Picked {
    Home::change_there(
        async move |server| remove_friend(&server, person).await,
        |directory, lists| directory.take(List::Friends, &lists, Kept(false)),
        cx,
    )
}

pub fn ask_to_unfriend(person: i64, name: &str, window: &mut Window, cx: &mut App) {
    let question = Question::new(
        cx.t_with("friends.removeConfirmTitle", &[("name", &name)]),
        cx.t("friends.removeConfirm"),
        cx.t("friends.remove"),
    );
    ask(question, move |_, cx| unfriend(person, cx), window, cx);
}

/// Goes to the conversation with it, which is started if there's none.
fn message_a_bot(bot: i64, cx: &mut App) -> Picked {
    Home::ask_there(
        async move |server| message_bot(&server, bot).await,
        |home, conversation, cx| {
            let mut to = None;
            home.change(|directory| to = directory.talks_to(&conversation), cx);
            to.into_iter().for_each(|route| go(route, cx));
        },
        cx,
    )
}

fn friend_item(person: i64, name: &SharedString, is: Option<Relation>, cx: &App) -> Item {
    let item = |key, path| Item::new(cx.t(key)).icon(path);
    match is {
        Some(Relation::Friend) => {
            let name = name.clone();
            item("app.personMenu.removeFriend", icon::USER_MINUS)
                .on_pick(move |window, cx| ask_to_unfriend(person, &name, window, cx))
        }
        Some(Relation::Outgoing) => item("app.personMenu.cancelRequest", icon::USER_XMARK)
            .on_pick_waiting(move |_, _, cx| unfriend(person, cx)),
        Some(Relation::Incoming) => item("app.personMenu.acceptRequest", icon::CHECK)
            .on_pick_waiting(move |_, _, cx| befriend(person, cx)),
        None => item("app.personMenu.addFriend", icon::USER_PLUS)
            .on_pick_waiting(move |_, _, cx| befriend(person, cx)),
    }
}

/// With somebody who's in that guild, once it's sure.
fn deed_item(deed: Deed, guild: (i64, &str), person: i64, name: &SharedString, cx: &App) -> Item {
    let (label, path, title, message, sure) = match deed {
        Deed::MakeOwner => (
            "guilds.memberList.makeOwner",
            icon::CROWN,
            "guilds.memberList.transfer.title",
            "guilds.memberList.transfer.message",
            "guilds.memberList.transfer.confirm",
        ),
        Deed::Kick => (
            "guilds.memberList.kick.button",
            icon::USER_SLASH,
            "guilds.memberList.kick.title",
            "guilds.memberList.kick.message",
            "guilds.memberList.kick.button",
        ),
        Deed::Ban => (
            "guilds.memberList.ban.button",
            icon::GAVEL,
            "guilds.memberList.ban.title",
            "guilds.memberList.ban.message",
            "guilds.memberList.ban.button",
        ),
    };
    let (guild, its_name, name) = (guild.0, SharedString::from(guild.1.to_owned()), name.clone());
    let item = Item::new(cx.t(label)).icon(path);
    let item = if deed == Deed::MakeOwner { item } else { item.danger() };
    item.on_pick(move |window, cx| {
        let question = Question::new(
            cx.t_with(title, &[("name", &name)]),
            cx.t_with(message, &[("name", &name), ("guild", &its_name)]),
            cx.t(sure),
        );
        let does = move |_: &mut Window, cx: &mut App| {
            Home::ask_there(
                async move |server| do_deed(&server, guild, person, deed).await,
                |_, (), _| {},
                cx,
            )
        };
        ask(question, does, window, cx);
    })
}

/// `guild`: the one they're looked at in. `at`: where the pointer is.
pub fn show_menu(
    home: &Entity<Home>,
    person: i64,
    guild: Option<i64>,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let directory = home.read(cx).directory();
    let name: SharedString = directory.name(person).to_owned().into();
    let (is_gone, is_bot) =
        directory.profile(person).map_or((false, false), |it| (it.deleted_at.is_some(), it.is_bot));
    let is_blocked = directory.is_blocked(person);
    let mut all: Vec<Entry> = Vec::new();
    if person != directory.me() {
        let message = Item::new(cx.t("app.personMenu.message")).icon(icon::MESSAGE);
        all.push(match is_bot {
            true => message.on_pick_waiting(move |_, _, cx| message_a_bot(person, cx)).into(),
            false => message.on_pick(move |_, cx| go(Route::Direct(person), cx)).into(),
        });
        if directory.has(List::Friends) && !is_bot && !is_gone && !is_blocked {
            let relation = directory.friends().relation(person);
            all.push(friend_item(person, &name, relation, cx).into());
        }
        all.push(Entry::Line);
        let guilds = home.read(cx).guilds();
        if let Some(guild) = guild.and_then(|guild| guilds.guild(guild)) {
            let deeds = guilds.deeds(guild.id, person, is_bot);
            let of = (guild.id, guild.name.as_str());
            let is_any = !deeds.is_empty();
            let deeds = deeds.into_iter();
            all.extend(deeds.map(|deed| deed_item(deed, of, person, &name, cx).into()));
            all.extend(is_any.then_some(Entry::Line));
        }
        if !is_gone {
            all.extend(safety::items(person, &name, is_blocked, cx).map(Entry::from));
            all.push(Entry::Line);
        }
    }
    drop(directory);
    all.push(copy_id(person, cx).into());
    menu::open(name, menu::at(at), all, window, cx);
}

pub fn copy_id(person: i64, cx: &App) -> Item {
    let copy = Item::new(cx.t("common.copyId.user")).icon(icon::ID_CARD);
    copy.on_pick(move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(person.to_string()));
    })
}
