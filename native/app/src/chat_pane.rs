//! A chat to read and to write in (`ChatPane.jsx`): its messages, who's typing, and the composer, or why nothing can be
//! written.

use std::rc::Rc;

use gpui::{
    AnyView, App, Context, Entity, EventEmitter, Focusable, KeyDownEvent, Render, Role,
    SharedString, StyleRefinement, Window, div, prelude::*, px,
};
use voicaw_client::chat::Chat;
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::RADIUS_LG;

use crate::composer::{Composer, HEIGHT};
use crate::look::Looks;
use crate::message_box::{Around, is_writing_elsewhere};
use crate::messages::{OpenChat, Told};
use crate::typing::Typing;
use crate::ui::{colour, text};

pub struct ChatPane {
    messages: Entity<OpenChat>,
    typing: Entity<Typing>,
    composer: Entity<Composer>,
    /// The newest message there was.
    newest: Option<i64>,
}

/// What the page has to do something about.
impl EventEmitter<Told> for ChatPane {}

impl ChatPane {
    /// `name`: of the chat. `empty`: what's said when there's nothing in it. `longest`: how long a message may be.
    pub fn new(
        chat: Chat,
        around: Rc<dyn Around>,
        name: SharedString,
        empty: impl Fn(&App) -> SharedString + 'static,
        longest: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let typing = cx.new(|_| Typing::new(chat.id(), around.clone()));
        let messages = cx.new(|cx| OpenChat::new(chat, around.clone(), empty, cx));
        let composer =
            cx.new(|cx| Composer::new(messages.clone(), around, name, longest, window, cx));
        cx.subscribe(&messages, Self::told_by_messages).detach();
        cx.observe(&messages, Self::changed).detach();
        // Ready to be written in, unless somebody's writing: a search that a message was found with stays open.
        if !is_writing_elsewhere(window, cx) {
            window.focus(&composer.focus_handle(cx), cx);
        }
        Self { messages, typing, composer, newest: None }
    }

    /// Whatever the server tells, of this chat or not, in the order it came.
    pub fn told(&self, news: &Rc<News>, cx: &mut App) {
        self.messages.read(cx).told(news);
        self.typing.update(cx, |typing, cx| typing.told(news, cx));
    }

    pub fn messages(&self) -> &Entity<OpenChat> {
        &self.messages
    }

    pub fn composer(&self) -> &Entity<Composer> {
        &self.composer
    }

    fn told_by_messages(&mut self, _: Entity<OpenChat>, told: &Told, cx: &mut Context<Self>) {
        let said = match told {
            Told::Sending => None,
            Told::NotSent(trouble) => {
                let why = Problem::chat(trouble, cx.language()).text;
                Some(cx.t_with("chat.composer.sendFailed", &[("error", &why)]))
            }
            Told::NotFound => Some(cx.t("chat.pane.jumpFailed")),
            Told::Pressed(message, target) => {
                return cx.emit(Told::Pressed(message.clone(), target.clone()));
            }
            Told::Read => return cx.emit(Told::Read),
        };
        self.composer.update(cx, |composer, cx| composer.say(said, cx));
    }

    fn changed(&mut self, messages: Entity<OpenChat>, cx: &mut Context<Self>) {
        let all = messages.read(cx).timeline().messages().iter().rev();
        let Some((id, by)) = all.filter_map(|one| Some((one.id.stored()?, one.by))).next() else {
            return;
        };
        if self.newest.replace(id) != Some(id) {
            self.typing.update(cx, |typing, cx| typing.stopped(by, cx));
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let is_escape = event.keystroke.key == "escape";
        if is_escape && self.composer.update(cx, |composer, cx| composer.stop_replying(cx)) {
            cx.stop_propagation();
        }
    }
}

impl Render for ChatPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        // Not drawn again whenever something's typed or somebody else is typing.
        let messages =
            AnyView::from(self.messages.clone()).cached(StyleRefinement::default().size_full());
        let under = if self.messages.read(cx).is_kept() {
            div()
                .id("only-kept")
                .role(Role::Status)
                .flex_none()
                .flex()
                .items_center()
                .min_h(px(HEIGHT))
                .mr(px(12.))
                .mb(px(12.))
                .ml(px(10.))
                .px(px(16.))
                .py(px(6.))
                .border_1()
                .border_color(colour(colours.border_dark))
                .rounded(px(RADIUS_LG))
                .bg(colour(colours.bg_elevated))
                .text_size(px(14.))
                .line_height(px(21.))
                .text_color(colour(colours.fg_muted))
                .child(text(cx.t("app.offline.chatNotice")))
                .into_any_element()
        } else {
            self.composer.clone().into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::key))
            .child(div().relative().flex_1().min_h_0().child(messages).child(self.typing.clone()))
            .child(under)
    }
}
