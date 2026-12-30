//! A message that's being edited in its place (`InlineMessageEdit.jsx`).

use std::rc::Rc;

use gpui::{
    ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Render, Role,
    SharedString, Window, div, prelude::*, px,
};

use crate::look::Looks;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::named::Named;
use crate::suggestions::Suggestions;
use crate::ui::{colour, text};

pub enum Edited {
    /// To this.
    Save(String),
    Cancel,
}

pub struct Edit {
    message_box: Entity<MessageBox>,
    suggestions: Entity<Suggestions>,
}

impl EventEmitter<Edited> for Edit {}

impl Focusable for Edit {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.message_box.focus_handle(cx)
    }
}

impl Edit {
    pub fn new(
        text: &str,
        around: Rc<dyn Around>,
        longest: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let label = cx.t("chat.message.editLabel");
        let message_box = cx.new(|cx| {
            let nothing = SharedString::default();
            let mut it = MessageBox::new(text, Some(longest), nothing, around.clone(), window, cx);
            it.set_label(label);
            it
        });
        cx.subscribe(&message_box, |this, _, event, cx| {
            if let BoxEvent::Submitted = event {
                this.save(cx);
            }
        })
        .detach();
        let suggestions = {
            let message_box = message_box.clone();
            cx.new(|cx| Suggestions::new(message_box, around, false, cx))
        };
        Self { message_box, suggestions }
    }

    fn save(&self, cx: &mut Context<Self>) {
        let text = self.message_box.read(cx).editor().message();
        // Emptied is the same as left alone.
        cx.emit(if text.trim().is_empty() { Edited::Cancel } else { Edited::Save(text) });
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            cx.emit(Edited::Cancel);
        }
    }
}

impl Render for Edit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let hint = cx.language().pieces("chat.message.editHint", None, &[]).into_iter();
        let hint = hint.map(|piece| {
            let words = text(piece.text);
            let Some(tag) = piece.tag else { return div().child(words).into_any_element() };
            let is_save = tag == "save";
            div()
                .id(tag)
                .role(Role::Link)
                .text_color(colour(colours.action_text))
                .hover(|it| it.underline())
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if is_save { this.save(cx) } else { cx.emit(Edited::Cancel) }
                }))
                .child(words)
                .named(if is_save { "save-edit" } else { "cancel-edit" })
                .into_any_element()
        });
        div()
            .pt(px(4.))
            .on_key_down(cx.listener(Self::key))
            .child(self.suggestions.clone())
            .child(
                div()
                    .rounded(px(8.))
                    .bg(colour(colours.bg_elevated))
                    // Before the box hears it.
                    .capture_key_down(cx.listener(|this, event, window, cx| {
                        if this.suggestions.update(cx, |it, cx| it.key(event, window, cx)) {
                            cx.stop_propagation();
                        }
                    }))
                    .child(self.message_box.clone())
                    .named("edit-box"),
            )
            .child(
                div()
                    .mt(px(2.))
                    .flex()
                    .flex_wrap()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(colour(colours.fg_muted))
                    .children(hint),
            )
    }
}
