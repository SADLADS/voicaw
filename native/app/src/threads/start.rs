//! The top of a thread, above its first message: what it's called, who started it, and the message it was started from
//! (`ThreadStart` in `ThreadPane.jsx`).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Context, Entity, EventEmitter, FontWeight, Render, Role, Window, div, prelude::*, px, relative,
};
use voicaw_client::chat::Message;
use voicaw_client::editor::Names;
use voicaw_client::guilds::Thread;

use crate::assets::icon;
use crate::known::Known;
use crate::look::Looks;
use crate::message_text::{Pressed, Target};
use crate::messages::{MessageRow, Told};
use crate::named::Named;
use crate::talk::Between;
use crate::ui::{TEXT, colour, icon, text};

const ROUND: f32 = 56.;
const SIGN: f32 = 24.;

pub struct ThreadStart {
    thread: Thread,
    started_from: Option<Entity<MessageRow>>,
    known: Rc<Between>,
}

/// What's pressed in the message.
impl EventEmitter<Told> for ThreadStart {}

impl ThreadStart {
    pub fn new(
        thread: Thread,
        started_from: Option<Arc<Message>>,
        known: Rc<Between>,
        cx: &mut Context<Self>,
    ) -> Self {
        let started_from = started_from.map(|message| {
            let row = cx.new(|cx| MessageRow::alone(&message, known.clone(), cx));
            cx.subscribe(&row, move |_, _, Pressed(target), cx| {
                // It's the channel's: nothing's done with it here.
                if !matches!(target, Target::Do(_)) {
                    cx.emit(Told::Pressed(message.clone(), target.clone()));
                }
            })
            .detach();
            row
        });
        Self { thread, started_from, known }
    }

    pub fn set(&mut self, thread: &Thread, cx: &mut Context<Self>) {
        self.thread = thread.clone();
        if let Some(row) = &self.started_from {
            row.update(cx, MessageRow::faces_changed);
        }
        cx.notify();
    }
}

impl Render for ThreadStart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let owner = self.thread.owner_id.map(|id| id.to_string());
        let by = owner.and_then(|id| Some((self.known.person(&id)?, self.known.shade(&id))));
        let by = by.map(|(name, shade)| {
            let shade = colour(shade.unwrap_or(colours.fg_muted));
            div()
                .mx(px(16.))
                .mb(px(12.))
                .flex()
                .flex_wrap()
                .text_size(px(14.))
                .line_height(px(21.))
                .text_color(colour(colours.fg_muted))
                .child(text(format!("{}\u{a0}", cx.t("guilds.threads.pane.startedBy"))))
                .child(div().font_weight(FontWeight::BOLD).text_color(shade).child(text(name)))
        });
        let sign = icon(icon::COMMENTS).size(px(SIGN * icon::wide(icon::COMMENTS)));
        let started_from = self.started_from.clone().map(|row| {
            div().pb(px(8.)).border_b_1().border_color(colour(colours.border_dark)).child(row)
        });
        div()
            .id("thread-start")
            .named("thread-start")
            .w_full()
            .pt(px(16.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .child(
                div()
                    .flex_none()
                    .size(px(ROUND))
                    .mx(px(16.))
                    .mb(px(8.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(colour(colours.bg_hover))
                    .child(sign.text_color(colour(colours.fg))),
            )
            .child(
                div()
                    .id("name")
                    .role(Role::Heading)
                    .aria_level(3)
                    .aria_label(self.thread.name.clone())
                    .mx(px(16.))
                    .mb(px(4.))
                    .text_size(px(24.))
                    .line_height(relative(1.2))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(self.thread.name.clone())),
            )
            .children(by)
            .children(started_from)
    }
}
