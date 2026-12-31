//! Telling whoever runs the server about somebody, or about a message (`ReportDialog.jsx`).

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, Render, Role, ScrollHandle, SharedString, Stateful, Task, Toggled,
    Window, div, prelude::*, px, size,
};
use voicaw_client::editor::Field;
use voicaw_client::problem::Problem;
use voicaw_client::reports::{CATEGORIES, LONGEST_NOTE, Reported, report};

use crate::button::{Button, Kind};
use crate::dialog::{self, Dialog, actions, body};
use crate::form::{Check, dot, field, framed_lines, framed_on_dialog};
use crate::home::Home;
use crate::look::Looks;
use crate::message_box::MessageBox;
use crate::named::Named;
use crate::safety::{set_blocked, set_webhook_blocked};
use crate::session::Sessions;
use crate::ui::{TEXT, colour, text, trouble};

/// Who, or what.
pub enum Target {
    Person(i64),
    /// A direct message, or one in a group, who wrote it, and what it says, which only goes along if that's ticked.
    Message {
        group: Option<Arc<str>>,
        message: i64,
        by: i64,
        text: Arc<str>,
    },
    /// A guild's, which the server can read itself.
    InGuild {
        message: i64,
        by: Writer,
    },
}

/// Who can be blocked along with it.
#[derive(Clone, Copy)]
pub enum Writer {
    Person(i64),
    Webhook(i64),
}

struct ReportDialog {
    target: Target,
    /// Whose it is.
    name: String,
    category: Option<usize>,
    /// Which of the categories the keyboard's at.
    at: usize,
    note: Entity<MessageBox>,
    is_shared: bool,
    also_blocks: bool,
    sending: Option<Task<()>>,
    trouble: Option<SharedString>,
    is_sent: bool,
    scroll: ScrollHandle,
    focus: FocusHandle,
    categories: FocusHandle,
}

impl EventEmitter<DismissEvent> for ReportDialog {}

impl Focusable for ReportDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// `name`: whose it is.
pub fn show_report_dialog(target: Target, name: String, window: &mut Window, cx: &mut App) {
    let title = match &target {
        Target::Person(_) => cx.t_with("chat.report.userTitle", &[("name", &name)]),
        Target::Message { .. } | Target::InGuild { .. } => cx.t("chat.report.messageTitle"),
    };
    let label = cx.t("chat.report.note");
    let note = field(Field::Lines, label, Some(LONGEST_NOTE), window, cx);
    note.update(cx, |note, _| {
        note.set_placeholder(SharedString::default());
        note.set_padding(size(px(12.), px(6.)));
    });
    let inside = cx.new(|cx| ReportDialog {
        target,
        name,
        category: None,
        at: 0,
        note,
        is_shared: false,
        also_blocks: false,
        sending: None,
        trouble: None,
        is_sent: false,
        scroll: ScrollHandle::new(),
        focus: cx.focus_handle(),
        categories: cx.focus_handle(),
    });
    let dialog = cx.new(|cx| Dialog::new(title, inside, cx));
    dialog::open(dialog, window, cx);
}

impl ReportDialog {
    fn writer(&self) -> Writer {
        match &self.target {
            Target::Person(person) | Target::Message { by: person, .. } => Writer::Person(*person),
            Target::InGuild { by, .. } => *by,
        }
    }

    fn can_block(&self, cx: &App) -> bool {
        let Some(home) = Home::of(cx) else { return false };
        let directory = home.read(cx).directory();
        match self.writer() {
            Writer::Person(id) => !directory.is_blocked(id),
            Writer::Webhook(id) => !directory.is_webhook_blocked(id),
        }
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let server = Sessions::of(cx).read(cx).server().cloned();
        let (Some(category), Some(server)) = (self.category, server) else { return };
        if self.sending.is_some() {
            return;
        }
        let what = match &self.target {
            Target::Person(person) => Reported::Person(*person),
            Target::InGuild { message, .. } => Reported::InGuild(*message),
            Target::Message { group, message, text, .. } => Reported::Message {
                group: group.clone(),
                message: *message,
                text: self.is_shared.then(|| text.to_string()),
            },
        };
        let note = self.note.read(cx).editor().text().to_owned();
        let (writer, also_blocks) = (self.writer(), self.also_blocks && self.can_block(cx));
        self.trouble = None;
        self.sending = Some(cx.spawn(async move |this, cx| {
            let mut done = report(&server, &what, CATEGORIES[category].0, &note)
                .await
                .map_err(|why| cx.update(|cx| Problem::server(&why, cx.language()).text.into()));
            if done.is_ok() && also_blocks {
                let blocked = cx.update(|cx| match writer {
                    Writer::Person(id) => set_blocked(id, true, cx),
                    Writer::Webhook(id) => set_webhook_blocked(id, true, cx),
                });
                done = blocked.await;
            }
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.sending = None;
                this.is_sent = done.is_ok();
                this.trouble = done.err();
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        (self.at, self.category) = (at, Some(at));
        cx.notify();
    }

    /// All of the categories are one stop for Tab.
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let count = CATEGORIES.len();
        match event.keystroke.key.as_str() {
            "down" | "right" => self.choose((self.at + 1) % count, cx),
            "up" | "left" => self.choose((self.at + count - 1) % count, cx),
            "space" => self.choose(self.at, cx),
            "enter" => self.send(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn category(&self, at: usize, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (is_chosen, label) = (self.category == Some(at), cx.t(CATEGORIES[at].1));
        let focus = (self.at == at).then_some(&self.categories);
        div()
            .id(("category", at))
            .role(Role::RadioButton)
            .aria_label(label.clone())
            .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
            .flex()
            .items_center()
            .gap(px(4.))
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.categories, cx);
                this.choose(at, cx);
            }))
            .child(dot(is_chosen, 13., focus, window, cx))
            .child(text(label))
            .named(CATEGORIES[at].0)
    }

    fn form(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted = colour(cx.colours().fg_muted);
        let hint = |said: &'static str, cx: &App| {
            let hint = div().my(px(4.)).text_size(px(13.)).line_height(px(19.5)).text_color(muted);
            hint.child(text(cx.t(said))).into_any_element()
        };
        let why = cx.t("chat.report.why");
        let legend = div()
            .mb(px(8.))
            .text_size(px(15.))
            .line_height(px(22.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text(why.clone()));
        let categories = div()
            .id("categories")
            .role(Role::RadioGroup)
            .aria_label(why)
            .track_focus(&self.categories.clone().tab_stop(true))
            .on_key_down(cx.listener(Self::key))
            .mt(px(9.))
            .mb(px(12.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(legend)
            .children((0..CATEGORIES.len()).map(|at| self.category(at, window, cx)));
        let frame = framed_on_dialog(&self.note, window, cx);
        let note = div()
            .mb(px(10.))
            .child(text(cx.t("chat.report.note")))
            .child(framed_lines(frame, &self.note, 3., 38., window, cx).named("note"));
        let mut parts = vec![
            hint("chat.report.intro", cx),
            categories.into_any_element(),
            note.into_any_element(),
        ];
        let this = cx.weak_entity();
        let ticked =
            |id: &'static str, is_on: bool, words: &str, which: fn(&mut Self) -> &mut bool| {
                let this = this.clone();
                let check =
                    Check::new(id, is_on).words(words).bold().on_change(move |is_on, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            *which(this) = is_on;
                            cx.notify();
                        });
                    });
                div().child(check).named(id).into_any_element()
            };
        if matches!(self.target, Target::Message { .. }) {
            let words = cx.t("chat.report.share");
            parts.push(ticked("share", self.is_shared, &words, |this| &mut this.is_shared));
            let says = if self.is_shared { "chat.report.shareOn" } else { "chat.report.shareOff" };
            parts.push(hint(says, cx));
        }
        if self.can_block(cx) {
            let words = cx.t_with("chat.report.alsoBlock", &[("name", &self.name)]);
            parts
                .push(ticked("also-block", self.also_blocks, &words, |this| &mut this.also_blocks));
        }
        parts.extend(self.trouble.clone().map(|why| trouble(why, cx).into_any_element()));
        parts
    }
}

impl Render for ReportDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .track_focus(&self.focus)
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(px(TEXT * 1.5));
        let close = |id, label: &'static str, kind, cx: &mut Context<Self>| {
            Button::new(id, cx.t(label))
                .kind(kind)
                .called(id)
                .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
        };
        if self.is_sent {
            let thanks = div().mb(px(16.)).child(text(cx.t("chat.report.thanks")));
            let done = close("done", "common.done", Kind::Primary, cx);
            return page
                .child(body(&self.scroll, [thanks.into_any_element()], window, cx))
                .child(actions(cx).child(done));
        }
        let cancel = close("cancel", "common.cancel", Kind::Secondary, cx);
        let send = Button::new("send", cx.t("chat.report.send"))
            .kind(Kind::Danger)
            .called("send-report")
            .disabled(self.category.is_none() || self.sending.is_some())
            .on_press(cx.listener(|this, _, _, cx| this.send(cx)));
        let form = self.form(window, cx);
        page.child(body(&self.scroll, form, window, cx))
            .child(actions(cx).child(cancel).child(send))
    }
}
