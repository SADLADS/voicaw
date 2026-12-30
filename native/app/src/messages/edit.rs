//! A message that's being edited in its place (`InlineMessageEdit.jsx`).

use std::rc::Rc;

use gpui::{
    ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Render, Role,
    SharedString, Window, div, prelude::*, px,
};

use crate::look::Looks;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::named::Named;
use crate::ui::{colour, text};

pub enum Edited {
    /// To this.
    Save(String),
    Cancel,
}

pub struct Edit(Entity<MessageBox>);

impl EventEmitter<Edited> for Edit {}

impl Focusable for Edit {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.0.focus_handle(cx)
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
            let mut it = MessageBox::new(text, Some(longest), nothing, around, window, cx);
            it.set_label(label);
            it
        });
        cx.subscribe(&message_box, |this, _, event, cx| {
            if let BoxEvent::Submitted = event {
                this.save(cx);
            }
        })
        .detach();
        Self(message_box)
    }

    fn save(&self, cx: &mut Context<Self>) {
        let text = self.0.read(cx).editor().message();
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
            .child(
                div()
                    .rounded(px(8.))
                    .bg(colour(colours.bg_elevated))
                    .child(self.0.clone())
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
