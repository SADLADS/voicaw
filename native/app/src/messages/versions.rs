//! What an edited message said before, the oldest first, and what it says now (`EditHistoryDialog.jsx`).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, Render, Role, ScrollHandle, SharedString, Task, Window, div, prelude::*, px,
};
use voicaw_client::chat::{Body, Message, Version, without_files};
use voicaw_client::dates::Moment;
use voicaw_client::problem::Problem;

use super::open::OpenChat;
use crate::button::{Button, Kind, Size};
use crate::dialog::{self, Dialog, actions, body};
use crate::known::Known;
use crate::look::Looks;
use crate::message_text::MessageText;
use crate::ui::{colour, text, tip, trouble};

struct Shown {
    of: Version,
    is_now: bool,
    /// None if it doesn't open.
    text: Option<Entity<MessageText>>,
}

struct Versions {
    chat: Entity<OpenChat>,
    message: Arc<Message>,
    known: Rc<dyn Known>,
    /// The last one's what it says now.
    versions: Option<Vec<Shown>>,
    trouble: Option<SharedString>,
    loading: Task<()>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for Versions {}

impl Focusable for Versions {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Opens them over the page.
pub fn show_versions(
    chat: Entity<OpenChat>,
    message: Arc<Message>,
    known: Rc<dyn Known>,
    window: &mut Window,
    cx: &mut App,
) {
    let versions = cx.new(|cx| {
        // It may be edited again meanwhile.
        cx.observe(&chat, |this: &mut Versions, chat, cx| {
            let id = this.message.id.stored();
            let now = id.and_then(|id| chat.read(cx).timeline().find(id).cloned());
            if let Some(now) = now.filter(|now| now.body != this.message.body) {
                this.message = now;
                this.load(cx);
            }
        })
        .detach();
        let mut this = Versions {
            chat,
            message,
            known,
            versions: None,
            trouble: None,
            loading: Task::ready(()),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        };
        this.load(cx);
        this
    });
    let title = cx.t("chat.editHistory.title");
    let dialog = cx.new(|cx| Dialog::new(title, versions, cx).width(560.));
    dialog::open(dialog, window, cx);
}

impl Versions {
    fn load(&mut self, cx: &mut Context<Self>) {
        let (chat, message) = (self.chat.read(cx).chat().clone(), self.message.clone());
        self.loading = cx.spawn(async move |this, cx| {
            let versions = chat.versions(&message).await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                match versions {
                    Ok(versions) => this.came(versions, cx),
                    Err(trouble) => {
                        this.trouble = Some(Problem::chat(&trouble, cx.language()).text.into());
                    }
                }
                cx.notify();
            });
        });
    }

    fn came(&mut self, versions: Vec<Version>, cx: &mut Context<Self>) {
        self.trouble = None;
        let now = Version {
            body: self.message.body.clone(),
            is_unsigned: false,
            at: self.message.edited_at,
            is_edited: true,
        };
        let count = versions.len();
        let versions = versions.into_iter().chain([now]).enumerate().map(|(index, of)| {
            // A file that was taken out isn't there any more.
            let words = of.body.text().map(|text| without_files(text, cx.language()));
            let known = self.known.clone();
            let text = words.map(|it| cx.new(|cx| MessageText::new(&it, false, known, cx)));
            Shown { of, is_now: index == count, text }
        });
        self.versions = Some(versions.collect());
    }
}

impl Shown {
    fn draw(&self, index: usize, cx: &App) -> AnyElement {
        let (colours, dates) = (cx.colours(), cx.dates());
        let which = match (self.is_now, self.of.is_edited) {
            (true, _) => "chat.editHistory.current",
            (false, true) => "chat.editHistory.edit",
            (false, false) => "chat.editHistory.original",
        };
        let small = || {
            div()
                .text_size(px(13.125))
                .line_height(px(19.6875))
                .text_color(colour(colours.fg_muted))
        };
        let at = match self.of.at.map(|at| Moment::here(at * 1000)) {
            Some(at) => {
                let exactly = format!("{}, {}", dates.date(at), dates.time_with_seconds(at));
                let short = format!("{}, {}", dates.date(at), dates.time(at));
                small().id(("at", index)).tooltip(tip(exactly)).child(text(short))
            }
            None => small().id(("at", index)).child(text(cx.t("chat.editHistory.unknownTime"))),
        };
        let doubt = |name: &'static str, words: &'static str, why: &'static str, shade| {
            div()
                .id((name, index))
                .italic()
                .text_size(px(13.125))
                .line_height(px(19.6875))
                .text_color(colour(shade))
                .tooltip(tip(cx.t(why)))
                .child(text(cx.t(words)))
        };
        let unsigned = self.of.is_unsigned.then(|| {
            let (words, why) = ("chat.message.unsigned", "chat.message.unsignedTitle");
            doubt("unsigned", words, why, colours.fg_muted)
        });
        let forged = matches!(self.of.body, Body::Forged).then(|| {
            let (words, why) = ("chat.message.unverified", "chat.message.unverifiedTitle");
            doubt("forged", words, why, colours.danger_text)
        });
        let about = div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(px(6.))
            .mb(px(4.))
            .child(div().font_weight(FontWeight::BOLD).child(text(cx.t(which))))
            .child(at)
            .children(unsigned)
            .children(forged);
        let said = match &self.text {
            Some(said) => said.clone().into_any_element(),
            None => div()
                .text_color(colour(colours.fg_muted))
                .child(text(cx.t("chat.editHistory.unreadable")))
                .into_any_element(),
        };
        let edge = if self.is_now { colours.accent } else { colours.border_dark };
        div()
            .id(("version", index))
            .role(Role::ListItem)
            .px(px(10.))
            .py(px(8.))
            .mb(px(8.))
            .border_1()
            .border_color(colour(edge))
            .rounded(px(6.))
            .bg(colour(colours.bg_subtle))
            .child(about)
            .child(said)
            .into_any_element()
    }
}

impl Render for Versions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = |name: &'static str, cx: &App| {
            let shade = colour(cx.colours().fg_muted);
            div().mb(px(16.)).text_color(shade).child(text(cx.t(name))).into_any_element()
        };
        let mut inside = Vec::new();
        match (&self.trouble, &self.versions) {
            (Some(why), _) => inside.push(trouble(why.clone(), cx).mb(px(16.)).into_any_element()),
            (None, None) => inside.push(hint("common.loading", cx)),
            (None, Some(versions)) => {
                if versions.len() == 1 {
                    inside.push(hint("chat.editHistory.none", cx));
                }
                inside.extend(versions.iter().enumerate().map(|(at, one)| one.draw(at, cx)));
            }
        }
        let close = Button::new("close", cx.t("common.close"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("close-versions")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        div()
            .track_focus(&self.focus)
            .min_h_0()
            .flex()
            .flex_col()
            .child(body(&self.scroll, inside, window, cx))
            .child(actions(cx).child(close))
    }
}
