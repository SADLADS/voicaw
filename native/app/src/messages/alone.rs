//! What a message says outside of its chat (`MessageContent` in `MessageList.jsx`): as in there, but nothing's done with it.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{Context, Entity, EventEmitter, Render, Window, prelude::*};
use voicaw_client::chat::Message;

use super::row::{Shows, polled, said, show_previews};
use crate::known::Known;
use crate::message_text::{MessageText, Pressed};

pub struct MessageAlone {
    text: Entity<MessageText>,
}

impl EventEmitter<Pressed> for MessageAlone {}

impl Shows for MessageAlone {
    fn text(&self) -> &Entity<MessageText> {
        &self.text
    }
}

impl MessageAlone {
    pub fn new(message: &Arc<Message>, known: &Rc<dyn Known>, cx: &mut Context<Self>) -> Self {
        let poll = polled(message, None, known, cx);
        if let Some(poll) = &poll {
            // Nobody votes here.
            poll.update(cx, |poll, cx| poll.set_kept(true, true, cx));
        }
        let text = said(message, poll.as_ref(), known, cx);
        show_previews(&text, message, &**known, cx);
        Self { text }
    }

    /// Somebody's called something else.
    pub fn faces_changed(&mut self, cx: &mut Context<Self>) {
        self.text.update(cx, MessageText::changed);
    }
}

impl Render for MessageAlone {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.text.clone()
    }
}
