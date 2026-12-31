//! What can be done with a conversation, by a right click on it in the list (`DmMenu.jsx`).

use std::rc::Rc;

use gpui::{App, Entity, Pixels, Point, SharedString, Window};
use voicaw_client::dates::Moment;
use voicaw_client::directory::{Change, Conversation, change_setting, mark_read};
use voicaw_client::pages::Route;

use crate::assets::icon;
use crate::clock::now;
use crate::home::Home;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Picked};
use crate::pages::go;
use crate::person_menu::copy_id;
use crate::safety;
use crate::session::Sessions;

/// For how many seconds, or until it's taken back. None: not any more.
pub type Muting = Option<Option<u32>>;

const MINUTE: u32 = 60;
const HOUR: u32 = 60 * MINUTE;
/// How long one can be muted for, in how many of what.
const MUTES: [(u32, &str, u64); 5] = [
    (15 * MINUTE, "guildAdmin.mute.forMinutes", 15),
    (HOUR, "guildAdmin.mute.forHours", 1),
    (3 * HOUR, "guildAdmin.mute.forHours", 3),
    (8 * HOUR, "guildAdmin.mute.forHours", 8),
    (24 * HOUR, "guildAdmin.mute.forHours", 24),
];

fn change(route: Route, change: Change, cx: &mut App) -> Picked {
    Home::change_there(
        async move |server| change_setting(&server, &route, change).await,
        |directory, setting| directory.take_setting(&setting),
        cx,
    )
}

/// When a mute ends: today by its time.
fn muted_until(until: Option<i64>, cx: &App) -> SharedString {
    let Some(until) = until else { return cx.t("guildAdmin.mute.untilUnmuted") };
    let (end, today) = (Moment::here(until * 1000), Moment::here(now()));
    let is_today = (end.year, end.month, end.day) == (today.year, today.month, today.day);
    let time = if is_today { cx.dates().time(end) } else { cx.dates().date_and_time(end) };
    cx.t_with("guildAdmin.mute.until", &[("time", &time)])
}

/// To mute something for as long as somebody picks, or not any more. `labels`: of the one and of the other. `muted`: until when.
pub fn mute_item(
    labels: (&'static str, &'static str),
    muted: Option<Option<i64>>,
    change: impl Fn(Muting, &mut App) -> Picked + 'static,
    cx: &App,
) -> Item {
    let change = Rc::new(change);
    if let Some(until) = muted {
        let unmute = Item::new(cx.t(labels.1)).icon(icon::BELL).hint(muted_until(until, cx));
        return unmute.on_pick_waiting(move |_, _, cx| change(None, cx));
    }
    Item::new(cx.t(labels.0)).icon(icon::BELL_SLASH).submenu(lasting(&change, cx))
}

/// As [`mute_item`], but to pick how long at once. `note`: what else there is to say.
pub fn mute_entries(
    labels: (&'static str, &'static str),
    muted: Option<Option<i64>>,
    note: Option<SharedString>,
    change: impl Fn(Muting, &mut App) -> Picked + 'static,
    cx: &App,
) -> Vec<Entry> {
    let change = Rc::new(change);
    if let Some(until) = muted {
        let unmute = Item::new(cx.t(labels.1)).icon(icon::BELL);
        let unmute = unmute.on_pick_waiting(move |_, _, cx| change(None, cx));
        return vec![unmute.into(), Entry::Words(None, muted_until(until, cx))];
    }
    let title = Entry::Words(Some(icon::BELL_SLASH), cx.t(labels.0));
    let note = note.map(|note| Entry::Words(None, note));
    [title].into_iter().chain(note).chain(lasting(&change, cx)).collect()
}

/// For how long.
fn lasting<C: Fn(Muting, &mut App) -> Picked + 'static>(change: &Rc<C>, cx: &App) -> Vec<Entry> {
    let one = |label: SharedString, seconds: Option<u32>| {
        let change = change.clone();
        Item::new(label).on_pick_waiting(move |_, _, cx| change(Some(seconds), cx)).into()
    };
    let lasting =
        MUTES.iter().map(|(seconds, key, count)| one(cx.t_count(key, *count, &[]), Some(*seconds)));
    lasting.chain([one(cx.t("guildAdmin.mute.untilTurnedOn"), None)]).collect()
}

/// Calls them, over the chat with them, or joins a group's call. None if there's a call already, or it can't be.
fn call_item(home: &Entity<Home>, of: &Route, cx: &mut App) -> Option<Item> {
    let has_calls = Sessions::of(cx).read(cx).config().has_calls;
    let home = home.read(cx);
    let calls = home.calling()?.read(cx).calls().clone();
    if !has_calls || calls.now().is_some() {
        return None;
    }
    let mut label = "chat.dmMenu.startCall";
    let start: Box<dyn Fn()> = match of {
        Route::Direct(id) => {
            let directory = home.directory();
            let person = directory.person(*id)?.clone();
            if directory.profile(*id).is_some_and(|it| it.deleted_at.is_some()) {
                return None;
            }
            Box::new(move || calls.start(person.clone()))
        }
        Route::Group(id) => {
            if calls.in_group(id).is_some() {
                label = "chat.dmMenu.joinCall";
            }
            let id = id.clone();
            Box::new(move || calls.start_in_group(&id))
        }
        _ => return None,
    };
    let to = of.clone();
    Some(Item::new(cx.t(label)).icon(icon::PHONE).on_pick(move |_, cx| {
        go(to.clone(), cx);
        start();
    }))
}

/// `at`: where the pointer is.
pub fn show_menu(
    home: &Entity<Home>,
    of: &Conversation,
    name: SharedString,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut all: Vec<Entry> = Vec::new();
    if of.unread > 0 {
        let route = of.route.clone();
        let read = Item::new(cx.t("chat.dmMenu.markRead")).icon(icon::CHECK_DOUBLE);
        let read = read.on_pick_waiting(move |_, _, cx| {
            let (there, here) = (route.clone(), route.clone());
            Home::change_there(
                async move |server| mark_read(&server, &there).await,
                move |directory, ()| directory.read(&here),
                cx,
            )
        });
        all.extend([read.into(), Entry::Line]);
    }
    if let Some(call) = call_item(home, &of.route, cx) {
        all.extend([call.into(), Entry::Line]);
    }
    let pin = if of.is_pinned { "chat.dmMenu.unpin" } else { "chat.dmMenu.pin" };
    let pin = Item::new(cx.t(pin)).icon(icon::THUMBTACK);
    let (route, to) = (of.route.clone(), Change::Pin(!of.is_pinned));
    all.push(pin.on_pick_waiting(move |_, _, cx| change(route.clone(), to, cx)).into());
    let muted = of.is_muted.then(|| home.read(cx).directory().muted_until(&of.route));
    let route = of.route.clone();
    let mute = move |to: Muting, cx: &mut App| {
        change(route.clone(), to.map_or(Change::Unmute, Change::Mute), cx)
    };
    all.push(mute_item(("chat.dmMenu.mute", "chat.dmMenu.unmute"), muted, mute, cx).into());

    let directory = home.read(cx).directory();
    let person = match &of.route {
        Route::Direct(person) => Some(*person),
        Route::Bot(id) => directory.bot(*id).map(|bot| bot.bot_id),
        _ => None,
    };
    if let Some(person) = person {
        let is_gone = directory.profile(person).is_some_and(|it| it.deleted_at.is_some());
        all.push(Entry::Line);
        if !is_gone && person != directory.me() {
            let safety = safety::items(person, &name, directory.is_blocked(person), cx);
            all.extend(safety.map(Entry::from));
            all.push(Entry::Line);
        }
        all.push(copy_id(person, cx).into());
    }
    drop(directory);
    menu::open(name, menu::at(at), all, window, cx);
}
