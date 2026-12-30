//! Where a chat's messages are written (`Composer.jsx`): the message box with what's answered and what went wrong over it,
//! and its buttons.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Hsla, MouseButton,
    Pixels, Render, Role, SharedString, Stateful, Task, Window, deferred, div, prelude::*, px,
};
use voicaw_client::chat::{Message, Onward, brief};
use voicaw_client::editor::Content;
use voicaw_client::theme::{RADIUS_LG, RADIUS_MD};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::emoji_picker::{EmojiPicker, Picked};
use crate::look::Looks;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::messages::OpenChat;
use crate::named::Named;
use crate::suggestions::Suggestions;
use crate::ui::{colour, icon, placed, text, with_bold};

/// The others forget that somebody types after 10 seconds, so they're told again before that.
const TELLS_AGAIN: Duration = Duration::from_secs(8);
/// When it was too soon after the last time: right after a message was sent.
const TOO_SOON: Duration = Duration::from_secs(1);

/// As high as the user's card beside it, `--vc-dock-height`.
pub const HEIGHT: f32 = 58.;

pub struct Composer {
    chat: Entity<OpenChat>,
    around: Rc<dyn Around>,
    /// Of the chat.
    name: SharedString,
    message_box: Entity<MessageBox>,
    suggestions: Entity<Suggestions>,
    reply_to: Option<Arc<Message>>,
    /// What's to be sent on here.
    onward: Option<Onward>,
    longest: usize,
    _onward: Task<()>,
    trouble: Option<SharedString>,
    /// While the others know that something's being typed.
    telling: Option<Task<()>>,
    picker: Option<Entity<EmojiPicker>>,
    /// Where the button that opens it is.
    emoji_button: Rc<Cell<Bounds<Pixels>>>,
}

impl Focusable for Composer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.message_box.focus_handle(cx)
    }
}

impl Composer {
    /// With what was typed when the chat was last left.
    pub fn new(
        chat: Entity<OpenChat>,
        around: Rc<dyn Around>,
        name: SharedString,
        longest: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let typed = chat.read(cx).chat().typed();
        let message_box = cx.new(|cx| {
            let nothing = SharedString::default();
            MessageBox::new(&typed, Some(longest), nothing, around.clone(), window, cx)
        });
        let suggestions = {
            let (message_box, around) = (message_box.clone(), around.clone());
            cx.new(|cx| Suggestions::new(message_box, around, true, cx))
        };
        cx.subscribe(&message_box, |this, _, event, cx| match event {
            BoxEvent::Changed { edited: true } => this.typed(cx),
            BoxEvent::Changed { edited: false } | BoxEvent::Files(_) => {}
            BoxEvent::Submitted => this.send(cx),
        })
        .detach();
        let here = chat.read(cx).chat().clone();
        let (onward, mut changes) = (here.onward(), here.onward_changes());
        let follows = cx.spawn(async move |this, cx| {
            // Fails when the chat's been left.
            while changes.changed().await.is_ok()
                && this
                    .update(cx, |this: &mut Self, cx| {
                        this.onward = here.onward();
                        cx.notify();
                    })
                    .is_ok()
            {}
        });
        Self {
            chat,
            around,
            name,
            message_box,
            suggestions,
            reply_to: None,
            onward,
            longest,
            _onward: follows,
            trouble: None,
            telling: None,
            picker: None,
            emoji_button: Rc::default(),
        }
    }

    /// Answers this one next.
    pub fn reply_to(&mut self, message: Arc<Message>, window: &mut Window, cx: &mut Context<Self>) {
        self.set_reply(Some(message), cx);
        window.focus(&self.message_box.focus_handle(cx), cx);
    }

    /// Says whether there was something to answer.
    pub fn stop_replying(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_reply(None, cx).is_some()
    }

    /// Gives the one that was to be answered until now.
    fn set_reply(
        &mut self,
        message: Option<Arc<Message>>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Message>> {
        let answered = message.as_ref().and_then(|message| message.id.stored());
        self.chat.update(cx, |chat, cx| chat.set_answered(answered, cx));
        cx.notify();
        std::mem::replace(&mut self.reply_to, message)
    }

    /// Says whether one was open.
    pub fn close_picker(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(picker) = self.picker.clone() else { return false };
        picker.update(cx, |picker, cx| picker.close(window, cx));
        true
    }

    fn emoji_pressed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_picker(window, cx) {
            return;
        }
        let (known, opener) = (self.around.clone(), self.emoji_button.clone());
        // It comes back to the box, wherever the keyboard was.
        window.focus(&self.message_box.focus_handle(cx), cx);
        let picker = cx.new(|cx| EmojiPicker::new(known, opener, window, cx));
        cx.subscribe(&picker, |this, picker, picked, cx| match picked {
            Picked::Emoji(emoji) => this.write_emoji(emoji.clone(), cx),
            Picked::Closed => {
                this.picker.take_if(|it| *it == picker);
                cx.notify();
            }
        })
        .detach();
        self.picker = Some(picker);
        cx.notify();
    }

    fn write_emoji(&self, emoji: String, cx: &mut Context<Self>) {
        let (message_box, around, id) =
            (self.message_box.clone(), self.around.clone(), cx.entity_id());
        cx.defer(move |cx| {
            cx.with_window(id, |window, cx| {
                window.focus(&message_box.focus_handle(cx), cx);
                message_box.update(cx, |it, cx| {
                    let written = Content::parse(&emoji, &*around);
                    it.edit(window, cx, |editor| editor.insert(&written));
                });
            });
        });
    }

    /// Something went wrong in the chat; or that's over.
    pub fn say(&mut self, trouble: Option<SharedString>, cx: &mut Context<Self>) {
        self.trouble = trouble;
        cx.notify();
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        let text = self.message_box.read(cx).editor().message();
        self.chat.read(cx).chat().keep_typed(&text);
        if text.trim().is_empty() {
            self.telling = None;
        } else {
            self.tell_typing(cx);
        }
        cx.notify();
    }

    fn tell_typing(&mut self, cx: &mut Context<Self>) {
        if self.telling.is_some() || !cx.settings().privacy.typing {
            return;
        }
        let chat = self.chat.read(cx).chat().clone();
        self.telling = Some(cx.spawn(async move |this, cx| {
            while chat.tell_typing().await {
                cx.background_executor().timer(TOO_SOON).await;
            }
            cx.background_executor().timer(TELLS_AGAIN).await;
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, _| this.telling = None);
        }));
    }

    fn is_ready(&self, cx: &App) -> bool {
        self.onward.is_some() || !self.message_box.read(cx).editor().text().trim().is_empty()
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let text = self.message_box.read(cx).editor().message();
        let text = text.trim();
        let onward = self.onward.as_ref().map(Onward::written);
        if onward.as_ref().is_some_and(|it| it.encode_utf16().count() > self.longest) {
            return self.say(Some(cx.t("chat.forward.tooLong")), cx);
        }
        if text.is_empty() && onward.is_none() {
            return;
        }
        self.trouble = None;
        if onward.is_some() {
            self.onward = None;
            self.chat.read(cx).chat().forget_onward();
        }
        let onward = onward.as_deref().map(|text| (text, None));
        if text.is_empty() {
            // What's answered waits for something that's written.
            return self.chat.update(cx, |chat, cx| chat.send(onward.as_slice(), cx));
        }
        let reply_to = self.set_reply(None, cx);
        self.message_box.update(cx, |this, cx| this.empty(cx));
        self.chat.update(cx, |chat, cx| {
            let all: Vec<_> = onward.into_iter().chain([(text, reply_to.as_deref())]).collect();
            chat.send(&all, cx);
        });
        cx.notify();
    }

    fn onward(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let what = self.onward.as_ref()?;
        let said = brief(&what.text, &*self.around, &cx.dates(), cx.language(), now());
        let shade = colour(cx.colours().fg_muted);
        let stop = cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
            this.chat.read(cx).chat().forget_onward();
        });
        let label = cx.t("chat.composer.cancelForward");
        let close = small_close("stop-forwarding", label, window, cx).on_click(stop);
        // The icon's box is wider than high.
        let sign = icon(icon::SHARE).size(px(14.)).text_color(shade);
        let sign = div().flex_none().w(px(17.5)).flex().justify_center().child(sign);
        let front = colour(cx.colours().fg);
        let title = div().flex_none().font_weight(FontWeight::BOLD).text_color(front);
        let title = title.child(text(cx.t("chat.composer.forwarding")));
        let said = div().min_w_0().truncate().child(text(said));
        let line = div().min_w_0().flex().items_center().gap(px(4.));
        let line = line.child(sign).child(title).child(said);
        Some(bar(shade, cx).child(line).child(close.named("stop-forwarding")).named("onward"))
    }

    fn answered(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let message = self.reply_to.as_ref()?;
        let name = self.around.person(&message.by.to_string());
        let name = name.unwrap_or_else(|| (*message.by_name).to_owned());
        let said = cx.language().pieces("chat.composer.replyingTo", None, &[("name", &name)]);
        let said = with_bold(&said, FontWeight::BOLD, Some(colour(cx.colours().fg)));
        let stop = cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
            this.stop_replying(cx);
        });
        let close = small_close("stop-replying", cx.t("common.close"), window, cx).on_click(stop);
        let shade = colour(cx.colours().fg_muted);
        Some(bar(shade, cx).child(div().min_w_0().child(said)).child(close))
    }

    fn trouble(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let said = self.trouble.clone()?;
        let shade = colour(cx.colours().danger_text);
        let done = cx.listener(|this, _: &gpui::ClickEvent, _, cx| this.say(None, cx));
        let close = small_close("trouble-seen", cx.t("common.close"), window, cx).on_click(done);
        // The icon's box is wider than high.
        let sign = icon(icon::TRIANGLE_EXCLAMATION).size(px(12.6)).text_color(shade);
        let sign = div().flex_none().w(px(15.75)).flex().justify_center().child(sign);
        let said = div().min_w_0().child(text(said));
        let said = div().min_w_0().flex().items_center().gap(px(6.)).child(sign).child(said);
        Some(bar(shade, cx).id("trouble").role(Role::Alert).child(said).child(close).named("said"))
    }
}

/// Over the box.
fn bar(shade: Hsla, cx: &App) -> Div {
    div()
        .flex()
        .justify_between()
        .items_center()
        .px(px(8.))
        .py(px(4.))
        .rounded_t(px(4.))
        .bg(colour(cx.colours().bg_elevated_hover))
        .text_size(px(14.))
        .line_height(px(21.))
        .text_color(shade)
}

/// The × of a bar.
fn small_close(
    id: &'static str,
    label: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .track_focus(&focus)
        .relative()
        .flex_none()
        .px(px(6.))
        .text_size(px(16.))
        .line_height(px(24.))
        .text_color(colour(cx.colours().fg_muted))
        .cursor_pointer()
        .child("×")
        .children(ring(&focus, 4., 0., window, cx))
}

/// Beside the box: only its icon, `size` high.
fn icon_button(
    id: &'static str,
    label: SharedString,
    (path, size): (&'static str, f32),
    (shade, over): (Hsla, Hsla),
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    div()
        .id(id)
        .group(id)
        .role(Role::Button)
        .aria_label(label)
        .track_focus(&focus)
        .relative()
        .flex_none()
        .p(px(8.))
        // A little wider than high.
        .w(px(size * 1.25 + 16.))
        .flex()
        .justify_center()
        .cursor_pointer()
        // Whoever types goes on.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .child(
            icon(path)
                .size(px(size))
                .text_color(shade)
                .group_hover(id, move |it| it.text_color(over)),
        )
        .children(ring(&focus, RADIUS_MD, 0., window, cx))
}

fn add_button(window: &mut Window, cx: &mut App) -> Div {
    const SIDE: Pixels = px(25.);
    let focus = own_focus("add".into(), window, cx).tab_stop(true);
    let colours = cx.colours();
    let button = div()
        .id("add")
        .role(Role::Button)
        .aria_label(cx.t("common.add"))
        .track_focus(&focus)
        .relative()
        .size(SIDE)
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colour(colours.fg_muted))
        .hover(|it| it.bg(colour(colours.fg)))
        .cursor_pointer()
        .child(icon(icon::PLUS).size(px(16.)).text_color(colour(colours.bg_elevated)))
        .children(ring(&focus, 12.5, 0., window, cx));
    div().flex_none().size(px(40.)).flex().items_center().justify_center().child(button)
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = cx.t_with("chat.composer.messagePlaceholder", &[("name", &self.name)]);
        self.message_box.update(cx, |this, _| this.set_placeholder(hint));
        let colours = cx.colours();
        let is_ready = self.is_ready(cx);
        let (muted, front) = (colour(colours.fg_muted), colour(colours.fg));
        let accent = colour(colours.accent_text);
        let shades = if is_ready { (accent, accent) } else { (muted, front) };
        let send = cx.listener(|this, _: &gpui::ClickEvent, _, cx| this.send(cx));
        let send_icon = (icon::PAPER_PLANE, 22.);
        let send = icon_button("send", cx.t("chat.composer.send"), send_icon, shades, window, cx)
            .on_click(send);
        let emoji_label = cx.t("chat.composer.emoji");
        let emoji = (icon::FACE_SMILE, 24.);
        let emoji = icon_button("emoji", emoji_label, emoji, (muted, front), window, cx)
            .aria_expanded(self.picker.is_some())
            .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                this.emoji_pressed(window, cx);
            }))
            .child(placed(&self.emoji_button));
        let picker = self.picker.clone().map(|picker| {
            let over = div().absolute().right_0().bottom_full().mb(px(8.)).child(picker);
            deferred(over).with_priority(1)
        });
        let is_writing = self.message_box.focus_handle(cx).contains_focused(window, cx);
        let edge = if is_writing { colours.border_light } else { colours.border_dark };
        div()
            .relative()
            .flex_none()
            .min_h(px(HEIGHT))
            .mr(px(12.))
            .mb(px(12.))
            // In line with the messages' pictures.
            .ml(px(10.))
            .border_1()
            .border_color(colour(edge))
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.bg_elevated))
            .children(self.onward(window, cx))
            .children(self.answered(window, cx))
            .children(self.trouble(window, cx))
            .child(self.suggestions.clone())
            .children(picker)
            .child(
                div()
                    .m(px(8.))
                    .flex()
                    .child(add_button(window, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .self_center()
                            // Before the box hears it.
                            .capture_key_down(cx.listener(|this, event, window, cx| {
                                if this.suggestions.update(cx, |it, cx| it.key(event, window, cx)) {
                                    cx.stop_propagation();
                                }
                            }))
                            .child(self.message_box.clone())
                            .named("message-box"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_start()
                            .gap(px(10.))
                            .child(emoji.named("emoji"))
                            .child(send.named("send")),
                    ),
            )
    }
}
