//! Where a chat's messages are written (`Composer.jsx`): the message box with what's answered and what went wrong over it,
//! and its buttons.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Hsla, MouseButton,
    Pixels, Render, Role, SharedString, Stateful, Task, Transformation, WeakEntity, Window,
    deferred, div, percentage, prelude::*, px,
};
use voicaw_client::chat::{Attached, Message, Onward, Poll, attached_in, brief, length_with};
use voicaw_client::commands::Entry as Command;
use voicaw_client::editor::{Content, Editor};
use voicaw_client::gifs::Gif;
use voicaw_client::problem::Problem;
use voicaw_client::theme::{DURATION_BASE, RADIUS_LG, RADIUS_MD};
use voicaw_sound::Recording;

use crate::assets::icon;
use crate::bot_form;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::commands::{self, CommandList, Filling};
use crate::emoji_picker::{EmojiPicker, Picked};
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Menu};
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::messages::{self, OpenChat};
use crate::named::Named;
use crate::poll_dialog::show_poll_dialog;
use crate::recorder::{Recorder, Told};
use crate::suggestions::Suggestions;
use crate::timestamp_dialog::show_timestamp_dialog;
use crate::tray::{Asked, Tray};
use crate::ui::{Moves, colour, icon, moving, placed, text, with_bold};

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
    commands: Entity<CommandList>,
    /// A command that's to be used, in the box's place.
    filling: Option<Entity<Filling>>,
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
    /// All that were attached, those too that were deleted from the text: undoing that brings them back.
    files: Vec<Attached>,
    tray: Entity<Tray>,
    /// How far what's uploaded for this chat is, in percent.
    uploaded: Option<u8>,
    _uploaded: Task<()>,
    /// The + button's, while it's open, and where that button is.
    menu: Option<WeakEntity<Menu>>,
    add_button: Rc<Cell<Bounds<Pixels>>>,
    /// It's pressed while its menu is open, which only closes it.
    closes_menu: bool,
    /// A voice message that's being recorded, in the box's place.
    recorder: Option<Entity<Recorder>>,
}

impl Focusable for Composer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.filling {
            Some(filling) => filling.focus_handle(cx),
            None => self.message_box.focus_handle(cx),
        }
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
        let commands = {
            let (chat, message_box, around) = (chat.clone(), message_box.clone(), around.clone());
            cx.new(|cx| CommandList::new(chat, message_box, around, cx))
        };
        cx.observe(&commands, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&commands, window, |this, _, commands::Picked(entry), window, cx| {
            this.fill_in(entry.clone(), window, cx);
        })
        .detach();
        cx.subscribe(&message_box, |this, _, event, cx| match event {
            BoxEvent::Changed { edited: true } => this.typed(cx),
            BoxEvent::Changed { edited: false } => {}
            BoxEvent::Files(item) => this.paste_files(item, cx),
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
        let files = chat.read(cx).chat().files();
        let tray = cx.new(|_| Tray::default());
        tray.update(cx, |tray, cx| tray.set(attached_in(&typed, &files), cx));
        cx.subscribe(&tray, |this, _, asked, cx| this.asked(asked, cx)).detach();
        let here = chat.read(cx).chat().clone();
        let (uploaded, mut changes) = (here.uploaded(), here.uploaded_changes());
        let uploads = cx.spawn(async move |this, cx| {
            // Fails when the chat's been left.
            while changes.changed().await.is_ok()
                && this
                    .update(cx, |this: &mut Self, cx| {
                        let now = here.uploaded();
                        if std::mem::replace(&mut this.uploaded, now) != now {
                            cx.notify();
                        }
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
            commands,
            filling: None,
            reply_to: None,
            onward,
            longest,
            _onward: follows,
            trouble: None,
            telling: None,
            picker: None,
            emoji_button: Rc::default(),
            files,
            tray,
            uploaded,
            _uploaded: uploads,
            menu: None,
            add_button: Rc::default(),
            closes_menu: false,
            recorder: None,
        }
    }

    /// Answers this one next.
    pub fn reply_to(&mut self, message: Arc<Message>, window: &mut Window, cx: &mut Context<Self>) {
        self.set_reply(Some(message), cx);
        window.focus(&self.focus_handle(cx), cx);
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
        let picker = cx.new(|cx| EmojiPicker::new(known, opener, window, cx).with_gifs());
        cx.subscribe(&picker, |this, picker, picked, cx| match picked {
            Picked::Emoji(emoji) => this.write(emoji, cx),
            Picked::Gif(gif) => this.send_gif(gif, cx),
            Picked::Closed => {
                this.picker.take_if(|it| *it == picker);
                cx.notify();
            }
        })
        .detach();
        self.picker = Some(picker);
        cx.notify();
    }

    /// Where the cursor is.
    fn write(&self, said: &str, cx: &mut Context<Self>) {
        let content = Content::parse(said, &*self.around);
        self.with_box(cx, move |editor| editor.insert(&content));
    }

    /// Changes what's written, and gives the box the keyboard.
    fn with_box(&self, cx: &mut Context<Self>, how: impl FnOnce(&mut Editor) + 'static) {
        let (message_box, id) = (self.message_box.clone(), cx.entity_id());
        // It isn't there while a command's filled in.
        let focus = self.focus_handle(cx);
        cx.defer(move |cx| {
            cx.with_window(id, |window, cx| {
                window.focus(&focus, cx);
                message_box.update(cx, |it, cx| it.edit(window, cx, how));
            });
        });
    }

    /// What's asked for by this command, in the place of the "/" that was typed for it.
    fn fill_in(&mut self, entry: Arc<Command>, window: &mut Window, cx: &mut Context<Self>) {
        self.message_box.update(cx, |it, cx| it.empty(cx));
        let (chat, around) = (self.chat.clone(), self.around.clone());
        let filling = cx.new(|cx| Filling::new(chat, around, entry, window, cx));
        cx.subscribe_in(&filling, window, |this, _, told, window, cx| match told {
            commands::Told::Over => {
                this.filling = None;
                this.with_box(cx, |_| {});
                cx.notify();
            }
            commands::Told::Form(form) => {
                bot_form::show(form.clone(), this.around.clone(), window, cx);
            }
        })
        .detach();
        window.focus(&filling.focus_handle(cx), cx);
        self.filling = Some(filling);
        cx.notify();
    }

    fn record(&mut self, cx: &mut Context<Self>) {
        if self.recorder.is_some() {
            return;
        }
        let Some(recording) = Recording::new() else {
            return self.say(Some(cx.t("media.voice.micFailed")), cx);
        };
        let recorder = cx.new(|cx| Recorder::new(recording, cx));
        cx.subscribe(&recorder, |this, _, told, cx| match told {
            Told::Over(why) => this.stop_recording(why.clone(), cx),
            Told::Send(file) => this.send_voice(file.clone(), cx),
        })
        .detach();
        let focus = recorder.focus_handle(cx);
        self.recorder = Some(recorder);
        let id = cx.entity_id();
        cx.defer(move |cx| {
            cx.with_window(id, |window, cx| window.focus(&focus, cx));
        });
        cx.notify();
    }

    /// Without sending it. Typing goes on. `why`: something went wrong.
    fn stop_recording(&mut self, why: Option<SharedString>, cx: &mut Context<Self>) {
        self.recorder = None;
        if why.is_some() {
            self.trouble = why;
        }
        self.with_box(cx, |_| {});
        cx.notify();
    }

    /// Whether there was a recording to delete.
    pub fn delete_recording(&mut self, cx: &mut Context<Self>) -> bool {
        let is_one = self.recorder.is_some();
        if is_one {
            self.stop_recording(None, cx);
        }
        is_one
    }

    /// As a message of its own: what's typed stays.
    fn send_voice(&mut self, file: Attached, cx: &mut Context<Self>) {
        self.stop_recording(None, cx);
        let text = format!("![{}](attachment:{})", file.name, file.number);
        let files = [file];
        let store = self.around.store().unwrap_or_default();
        if length_with(&text, &files, &store) > self.longest {
            return self.say(Some(cx.t("media.voice.tooLong")), cx);
        }
        self.say(None, cx);
        let reply_to = self.set_reply(None, cx);
        self.chat.update(cx, |chat, cx| {
            chat.send(&[(&text, &files, reply_to.as_deref())], cx);
        });
    }

    /// Likewise.
    fn send_gif(&mut self, gif: &Gif, cx: &mut Context<Self>) {
        self.say(None, cx);
        let reply_to = self.set_reply(None, cx);
        self.chat.update(cx, |chat, cx| {
            chat.send(&[(&gif.written(), &[], reply_to.as_deref())], cx);
        });
    }

    /// Goes out as a message of its own, too. Its dialog stays until it's sent.
    fn make_poll(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (this, longest) = (cx.weak_entity(), self.longest);
        let send = move |poll: Poll, cx: &mut App| {
            if poll.text().encode_utf16().count() > longest {
                return Task::ready(Err(cx.t("chat.pane.pollTooLong")));
            }
            let sent = this.update(cx, |this, cx| {
                let reply_to = this.reply_to.clone();
                this.chat.update(cx, |chat, cx| chat.send_poll(&poll, reply_to.as_deref(), cx))
            });
            // The chat's been left.
            let Ok(sent) = sent else { return Task::ready(Ok(())) };
            let this = this.clone();
            cx.spawn(async move |cx| {
                let sent = sent.await;
                cx.update(|cx| match sent {
                    Ok(()) => {
                        let _ = this.update(cx, |this, cx| this.set_reply(None, cx));
                        Ok(())
                    }
                    Err(why) => Err(Problem::chat(&why, cx.language()).text.into()),
                })
            })
        };
        show_poll_dialog(None, self.around.clone(), send, window, cx);
    }

    pub fn set_name(&mut self, name: SharedString, cx: &mut Context<Self>) {
        self.name = name;
        cx.notify();
    }

    pub(crate) fn name(&self) -> &SharedString {
        &self.name
    }

    pub(crate) fn around(&self) -> &Rc<dyn Around> {
        &self.around
    }

    pub(crate) fn trouble_said(&self) -> Option<&SharedString> {
        self.trouble.as_ref()
    }

    pub(crate) fn uploaded(&self) -> Option<u8> {
        self.uploaded
    }

    /// Where the cursor is, with the keyboard there again.
    pub(crate) fn add_files(&mut self, files: Vec<Attached>, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        let names: Vec<_> =
            files.iter().map(|file| (file.number, String::from(&*file.name))).collect();
        self.files.extend(files);
        self.keep_files(cx);
        self.with_box(cx, |editor| editor.insert_attachments(names));
    }

    fn keep_files(&self, cx: &App) {
        self.chat.read(cx).chat().keep_files(self.files.clone());
    }

    fn asked(&mut self, asked: &Asked, cx: &mut Context<Self>) {
        match *asked {
            Asked::Remove(number) => {
                self.files.retain(|file| file.number != number);
                self.with_box(cx, move |editor| editor.remove_attachment(number));
            }
            Asked::Spoiler(number) => {
                let file = self.files.iter_mut().find(|file| file.number == number);
                if let Some(file) = file {
                    file.is_spoiler = !file.is_spoiler;
                }
                self.show_files(cx);
            }
        }
        self.keep_files(cx);
    }

    /// Those that are still in the text.
    fn show_files(&self, cx: &mut Context<Self>) {
        let text = self.message_box.read(cx).editor().message();
        let files = attached_in(&text, &self.files);
        self.tray.update(cx, |tray, cx| tray.set(files, cx));
    }

    fn add_pressed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.closes_menu) {
            return;
        }
        let this = cx.weak_entity();
        let upload = Item::new(cx.t("chat.composer.uploadFile")).icon(icon::UPLOAD);
        let upload = upload.on_pick(move |_, cx| {
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, cx| this.pick_files(cx));
        });
        let this = cx.weak_entity();
        let voice = Item::new(cx.t("media.voice.menuItem")).icon(icon::MICROPHONE);
        let voice = voice.on_pick(move |_, cx| {
            let _ = this.update(cx, |this, cx| this.record(cx));
        });
        let (label, at) = (cx.t("common.add"), self.add_button.get());
        let this = cx.weak_entity();
        let poll = Item::new(cx.t("chat.composer.createPoll")).icon(icon::SQUARE_POLL_HORIZONTAL);
        let poll = poll.on_pick(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.make_poll(window, cx));
        });
        let this = cx.weak_entity();
        let time = Item::new(cx.t("chat.composer.timestamps")).icon(icon::CLOCK);
        let time = time.on_pick(move |window, cx| {
            let this = this.clone();
            let insert = move |at: i64, style: char, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.write(&format!("<t:{at}:{style}> "), cx);
                });
            };
            show_timestamp_dialog(insert, window, cx);
        });
        let chat = self.chat.downgrade();
        let thread = self.around.may().thread.then(|| {
            let thread = Item::new(cx.t("chat.composer.createThread")).icon(icon::COMMENTS);
            thread.on_pick(move |_, cx| {
                let _ = chat.update(cx, |_, cx| cx.emit(messages::Told::Thread(None)));
            })
        });
        let entries = [Some(upload), Some(poll), thread, Some(voice), Some(time)];
        let entries = entries.into_iter().flatten().map(Entry::from);
        let menu = cx.new(|cx| Menu::new(label, at, entries, window, cx).over());
        cx.observe_release(&menu, |this, _, cx| {
            this.menu = None;
            cx.notify();
        })
        .detach();
        self.menu = Some(menu.downgrade());
        menu::show(menu, window, cx);
        cx.notify();
    }

    /// Something went wrong in the chat; or that's over.
    pub fn say(&mut self, trouble: Option<SharedString>, cx: &mut Context<Self>) {
        self.trouble = trouble;
        cx.notify();
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        let text = self.message_box.read(cx).editor().message();
        self.chat.read(cx).chat().keep_typed(&text);
        self.show_files(cx);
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
        // The rest was deleted from it.
        let files = attached_in(text, &self.files);
        let store = self.around.store().unwrap_or_default();
        let length = if files.is_empty() { 0 } else { length_with(text, &files, &store) };
        if length > self.longest {
            let more = (length - self.longest) as u64;
            return self.say(Some(cx.t_count("chat.composer.tooLongWithLinks", more, &[])), cx);
        }
        self.trouble = None;
        if onward.is_some() {
            self.onward = None;
            self.chat.read(cx).chat().forget_onward();
        }
        let onward = onward.as_deref().map(|text| (text, &[][..], None));
        if text.is_empty() {
            // What's answered waits for something that's written.
            return self.chat.update(cx, |chat, cx| chat.send(onward.as_slice(), cx));
        }
        let reply_to = self.set_reply(None, cx);
        self.message_box.update(cx, |this, cx| this.empty(cx));
        self.files.clear();
        self.keep_files(cx);
        self.show_files(cx);
        self.chat.update(cx, |chat, cx| {
            let all: Vec<_> =
                onward.into_iter().chain([(text, &files[..], reply_to.as_deref())]).collect();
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

/// `is_open`: its menu.
fn add_button(is_open: bool, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    const SIDE: Pixels = px(25.);
    const MOVES: Moves =
        Moves { lasts: Duration::from_millis(DURATION_BASE as u64), ease: [0.2, 0., 0., 1.] };
    let focus = own_focus("add".into(), window, cx).tab_stop(true);
    let colours = cx.colours();
    let turned = moving("turned", if is_open { 1. } else { 0. }, MOVES, window, cx);
    let turned = Transformation::rotate(percentage(turned / 8.));
    div()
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
        .aria_expanded(is_open)
        .bg(colour(if is_open { colours.fg } else { colours.fg_muted }))
        .hover(|it| it.bg(colour(colours.fg)))
        .cursor_pointer()
        .child(
            icon(icon::PLUS)
                .size(px(16.))
                .text_color(colour(colours.bg_elevated))
                .with_transformation(turned),
        )
        .children(ring(&focus, 12.5, 0., window, cx))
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
        // Lit as long as its picker's open.
        let emoji_shades = (if self.picker.is_some() { front } else { muted }, front);
        let emoji = icon_button("emoji", emoji_label, emoji, emoji_shades, window, cx)
            .aria_expanded(self.picker.is_some())
            .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                this.emoji_pressed(window, cx);
            }))
            .child(placed(&self.emoji_button));
        let picker = self.picker.clone().map(|picker| {
            let over = div().absolute().right_0().bottom_full().mb(px(8.)).child(picker);
            deferred(over).with_priority(1)
        });
        let is_writing = match &self.filling {
            Some(filling) => filling.read(cx).has_keyboard(window, cx),
            None => self.message_box.focus_handle(cx).contains_focused(window, cx),
        };
        let add = add_button(self.menu.is_some(), window, cx)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.closes_menu = this.menu.is_some()),
            )
            .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                this.add_pressed(window, cx);
            }));
        let add = div()
            .relative()
            .flex_none()
            .size(px(40.))
            .flex()
            .items_center()
            .justify_center()
            .child(placed(&self.add_button))
            .child(add.named("add"));
        let row = match (self.recorder.clone(), self.filling.clone()) {
            (_, Some(filling)) => div().child(filling),
            (Some(recorder), None) => div().m(px(8.)).flex().child(recorder),
            (None, None) => div()
                .m(px(8.))
                .flex()
                .children((!self.around.is_text_only()).then_some(add))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .self_center()
                        // Before the box hears it.
                        .capture_key_down(cx.listener(|this, event, window, cx| {
                            if this.commands.update(cx, |it, cx| it.key(event, cx))
                                || this.suggestions.update(cx, |it, cx| it.key(event, window, cx))
                            {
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
        };
        let has_commands = self.commands.read(cx).is_open();
        let edge = if is_writing { colours.border_light } else { colours.border_dark };
        let whole = div()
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
            .child(self.tray.clone())
            .child(self.commands.clone())
            // Those for a command come first.
            .children((!has_commands).then(|| self.suggestions.clone()))
            .children(picker)
            .child(row);
        div().flex_none().flex().flex_col().child(whole).children(self.how_far(cx))
    }
}
