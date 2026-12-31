//! Blocking somebody, and telling whoever runs the server about them (`safetyDialogs.js`, `SafetyDialogs.jsx`).

use gpui::{App, ClipboardItem, Pixels, Point, SharedString, Window};
use voicaw_client::directory::{self, Kept, List};

use crate::assets::icon;
use crate::dialog::{Question, ask};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Picked};
use crate::report_dialog::{Target, show_report_dialog};

pub fn set_blocked(person: i64, is_blocked: bool, cx: &mut App) -> Picked {
    Home::change_there(
        async move |server| directory::set_blocked(&server, person, is_blocked).await,
        |directory, lists| directory.take(List::Blocks, &lists, Kept(false)),
        cx,
    )
}

pub fn set_webhook_blocked(webhook: i64, is_blocked: bool, cx: &mut App) -> Picked {
    Home::change_there(
        async move |server| directory::set_webhook_blocked(&server, webhook, is_blocked).await,
        |directory, lists| directory.take(List::Blocks, &lists, Kept(false)),
        cx,
    )
}

/// Of a message that a webhook sent, which has nobody behind it.
pub fn webhook_menu(
    webhook: i64,
    name: &str,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(home) = Home::of(cx) else { return };
    let is_blocked = home.read(cx).directory().is_webhook_blocked(webhook);
    let title: SharedString = name.to_owned().into();
    let block = if is_blocked {
        let item = Item::new(cx.t("chat.blocked.unblockWebhook")).icon(icon::BAN);
        item.on_pick_waiting(move |_, _, cx| set_webhook_blocked(webhook, false, cx))
    } else {
        let name = title.clone();
        let item = Item::new(cx.t("chat.blocked.blockWebhook")).icon(icon::BAN).danger();
        item.on_pick(move |window, cx| {
            let question = Question::new(
                cx.t_with("chat.blocked.confirmTitle", &[("name", &name)]),
                cx.t("chat.blocked.confirmWebhook"),
                cx.t("chat.blocked.blockWebhook"),
            );
            ask(question, move |_, cx| set_webhook_blocked(webhook, true, cx), window, cx);
        })
    };
    let copy = Item::new(cx.t("common.copyId.webhook")).icon(icon::ID_CARD);
    let copy = copy.on_pick(move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(webhook.to_string()));
    });
    menu::open(title, menu::at(at), vec![block.into(), Entry::Line, copy.into()], window, cx);
}

/// What's in the menu of somebody else.
pub fn items(person: i64, name: &SharedString, is_blocked: bool, cx: &App) -> [Item; 2] {
    let block = if is_blocked {
        let item = Item::new(cx.t("chat.blocked.unblock")).icon(icon::BAN);
        item.on_pick_waiting(move |_, _, cx| set_blocked(person, false, cx))
    } else {
        let name = name.clone();
        let item = Item::new(cx.t("chat.blocked.block")).icon(icon::BAN).danger();
        item.on_pick(move |window, cx| ask_to_block(person, &name, window, cx))
    };
    let name = name.clone();
    let report = Item::new(cx.t("chat.report.menuUser")).icon(icon::FLAG).danger();
    let report = report.on_pick(move |window, cx| {
        show_report_dialog(Target::Person(person), name.to_string(), window, cx);
    });
    [block, report]
}

fn ask_to_block(person: i64, name: &str, window: &mut Window, cx: &mut App) {
    let question = Question::new(
        cx.t_with("chat.blocked.confirmTitle", &[("name", &name)]),
        cx.t("chat.blocked.confirm"),
        cx.t("chat.blocked.block"),
    );
    ask(question, move |_, cx| set_blocked(person, true, cx), window, cx);
}
