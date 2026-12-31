//! A chat to read and to write in (`ChatPane.jsx`): its messages, who's typing, and the composer, or why nothing can be
//! written.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyView, App, Bounds, ClipboardItem, Context, Div, DragMoveEvent, Entity, EventEmitter,
    ExternalPaths, FocusHandle, Focusable, FontWeight, KeyDownEvent, Pixels, Point, Render, Role,
    SharedString, Task, Window, div, prelude::*, px,
};
use voicaw_client::bots::Outcome;
use voicaw_client::chat::{Chat, Id, Message, Onward, Poll, Reaction, Trouble, copied, shortened};
use voicaw_client::commands::On;
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::{RADIUS_LG, RADIUS_MD, TEXT_SM};

use crate::bot_form;
use crate::button::{Button, Kind, Size};
use crate::clock::now;
use crate::commands::called;
use crate::composer::{Composer, HEIGHT};
use crate::composer_files::drop_here;
use crate::dialog::{Question, ask};
use crate::emoji_picker::{self, EmojiPicker, Picked};
use crate::frame::Frame;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Menu};
use crate::message_box::{Around, is_writing_elsewhere};
use crate::message_text::{Act, Target};
use crate::messages::{
    Allowed, Edit, Edited, OpenChat, Told, show_reactions, show_versions, show_voters,
};
use crate::named::cached;
use crate::poll_dialog::show_poll_dialog;
use crate::toast;
use crate::typing::Typing;
use crate::ui::{colour, falls, text};

pub struct ChatPane {
    messages: Entity<OpenChat>,
    typing: Entity<Typing>,
    composer: Entity<Composer>,
    /// The newest message there was.
    newest: Option<i64>,
    /// There are newer ones than those that are shown.
    is_older: bool,
    around: Rc<dyn Around>,
    longest: usize,
    editing: Option<Editing>,
    /// What a message is reacted to with is being picked.
    reacting: Option<Reacting>,
    /// Files are dragged over the window.
    is_dropping: bool,
    /// Why nothing can be written there, if nothing can.
    closed: Option<SharedString>,
    /// Has the keyboard while there's nothing to write in.
    focus: FocusHandle,
}

struct Reacting {
    message: i64,
    /// What was pressed for it.
    at: Bounds<Pixels>,
    picker: Entity<EmojiPicker>,
}

struct Editing {
    message: i64,
    edit: Entity<Edit>,
    /// The server has it, but hasn't answered.
    is_saving: bool,
}

/// What the page has to do something about.
impl EventEmitter<Told> for ChatPane {}

impl Focusable for ChatPane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.why_closed(cx).is_none() {
            self.composer.focus_handle(cx)
        } else {
            self.focus.clone()
        }
    }
}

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
            cx.new(|cx| Composer::new(messages.clone(), around.clone(), name, longest, window, cx));
        cx.subscribe(&messages, Self::told_by_messages).detach();
        cx.observe(&messages, Self::changed).detach();
        // Ready to be written in, unless somebody's writing: a search that a message was found with stays open.
        if !is_writing_elsewhere(window, cx) {
            window.focus(&composer.focus_handle(cx), cx);
        }
        Self {
            messages,
            typing,
            composer,
            newest: None,
            is_older: false,
            around,
            longest,
            editing: None,
            reacting: None,
            is_dropping: false,
            closed: None,
            focus: cx.focus_handle(),
        }
    }

    /// `why`: nothing can be written there.
    pub fn set_closed(&mut self, why: Option<SharedString>, cx: &mut Context<Self>) {
        if self.closed == why {
            return;
        }
        let list = self.messages.read(cx).list().clone();
        list.update(cx, |list, cx| list.set_closed(why.is_some(), cx));
        self.closed = why;
        cx.notify();
    }

    fn why_closed(&self, cx: &App) -> Option<SharedString> {
        match self.messages.read(cx).is_kept() {
            true => Some(cx.t("app.offline.chatNotice")),
            false => self.closed.clone(),
        }
    }

    /// Somebody's called something else, looks different, or is blocked or not any more. `name`: of the chat.
    pub fn faces_changed(&self, name: SharedString, cx: &mut Context<Self>) {
        self.messages.update(cx, OpenChat::faces_changed);
        self.typing.update(cx, |_, cx| cx.notify());
        self.composer.update(cx, |composer, cx| composer.set_name(name, cx));
    }

    /// It's with what can be written in, or with what's in its place.
    fn keep_keyboard(&self, is_closed: bool, window: &mut Window, cx: &mut App) {
        let composer = self.composer.focus_handle(cx);
        if is_closed && composer.is_focused(window) {
            window.focus(&self.focus, cx);
        } else if !is_closed && self.focus.is_focused(window) {
            window.focus(&composer, cx);
        }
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
            Told::NotTimed => Some(cx.t("chat.pane.pollTimerFailed")),
            Told::NotFound => Some(cx.t("chat.pane.jumpFailed")),
            Told::Pressed(message, Target::Do(act)) => {
                return self.does(message.clone(), act.clone(), cx);
            }
            Told::Pressed(message, Target::Versions) => {
                return self.does(message.clone(), Act::Versions, cx);
            }
            Told::Pressed(
                message,
                target @ (Target::Voters(_) | Target::RemoveAnswer(_) | Target::EndPoll),
            ) => {
                let Some(id) = message.id.stored() else { return };
                let target = target.clone();
                return Self::in_window(cx, move |this, window, cx| {
                    this.polled(id, target, window, cx);
                });
            }
            Told::Pressed(message, target) => {
                return cx.emit(Told::Pressed(message.clone(), target.clone()));
            }
            Told::Forward(what) => return cx.emit(Told::Forward(what.clone())),
            Told::Report(message) => return cx.emit(Told::Report(message.clone())),
            Told::Thread(from) => return cx.emit(Told::Thread(from.clone())),
            Told::Read => return cx.emit(Told::Read),
            Told::PinsChanged => return,
            Told::Form(form) => {
                let form = form.clone();
                return Self::in_window(cx, move |this, window, cx| {
                    bot_form::show(form, this.around.clone(), window, cx);
                });
            }
        };
        self.composer.update(cx, |composer, cx| composer.say(said, cx));
    }

    /// Once it's known which window this is in.
    fn does(&self, message: Arc<Message>, act: Act, cx: &mut Context<Self>) {
        Self::in_window(cx, move |this, window, cx| this.act(message, act, window, cx));
    }

    fn in_window(
        cx: &mut Context<Self>,
        does: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let this = cx.entity();
        cx.defer(move |cx| {
            cx.with_window(this.entity_id(), |window, cx| {
                this.update(cx, |this, cx| does(this, window, cx));
            });
        });
    }

    /// What was pressed in a poll, that has to be asked about or opens something.
    fn polled(&self, message: i64, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let messages = self.messages.clone();
        let (question, answer) = match target {
            Target::Voters(chosen) => {
                return show_voters(&messages, message, self.around.clone(), chosen, window, cx);
            }
            Target::RemoveAnswer(answer) => {
                let messages = messages.read(cx);
                let Some(of) = messages.timeline().find(message) else { return };
                let Some(poll) = of.body.text().and_then(|text| Poll::read(text)) else { return };
                let poll = poll.with_added(&of.reactions, of.by, None);
                let Some(one) = poll.options.iter().find(|one| one.id == answer) else { return };
                let title = cx.t("chat.poll.removeAnswer");
                let asks = cx.t_with("chat.poll.removeAnswerConfirm", &[("answer", &one.text)]);
                (Question::new(title, asks, cx.t("common.remove")), Some(answer))
            }
            _ => {
                let title = cx.t("chat.poll.end");
                (Question::new(title.clone(), cx.t("chat.poll.endConfirm"), title), None)
            }
        };
        let does = move |_: &mut Window, cx: &mut App| {
            let done = messages.update(cx, |chat, cx| match &answer {
                Some(answer) => chat.remove_answer(message, answer, cx),
                None => chat.end_poll(message, cx),
            });
            cx.spawn(async move |cx| {
                let done = done.await;
                done.map_err(|why| cx.update(|cx| Problem::chat(&why, cx.language()).text.into()))
            })
        };
        ask(question.ready(), does, window, cx);
    }

    fn act(
        &mut self,
        message: Arc<Message>,
        act: Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match act {
            Act::Menu(at) => self.open_menu(&message, at, window, cx),
            Act::React(emoji) => self.react(&message, &emoji, cx),
            Act::AddReaction(at) => self.pick_reaction(&message, at, window, cx),
            Act::Reactions(first) => {
                if let Some(id) = message.id.stored() {
                    let (messages, known) = (self.messages.clone(), self.around.clone());
                    show_reactions(messages, id, known, first, window, cx);
                }
            }
            Act::Reply => {
                self.composer.update(cx, |composer, cx| composer.reply_to(message, window, cx));
            }
            Act::Forward => {
                if let Some(what) = Onward::of(&message) {
                    cx.emit(Told::Forward(what));
                }
            }
            Act::Report => cx.emit(Told::Report(message)),
            Act::Edit => self.edit(&message, window, cx),
            Act::Pin => self.pin(&message, cx),
            Act::Thread => cx.emit(Told::Thread(Some(message))),
            Act::Copy => {
                if let Some(said) = message.body.text() {
                    let (dates, language) = (cx.dates(), cx.language());
                    let said = copied(said, &*self.around, &dates, language, now());
                    cx.write_to_clipboard(ClipboardItem::new_string(said));
                }
            }
            Act::Versions => {
                show_versions(self.messages.clone(), message, self.around.clone(), window, cx);
            }
            Act::RemovePreviews { asks } => self.remove_previews(&message, asks, window, cx),
            Act::Delete { asks } => self.delete(&message, asks, window, cx),
        }
    }

    fn react(&self, message: &Message, emoji: &Arc<str>, cx: &mut Context<Self>) {
        let Some(id) = message.id.stored() else { return };
        let messages = &self.messages;
        let me = messages.read(cx).chat().me();
        let now = messages.read(cx).timeline().find(id);
        let has_it = |one: &Reaction| one.by == me && one.emoji == *emoji;
        // Every one that's added counts, for which are offered first.
        if now.is_some_and(|now| !now.reactions.iter().any(has_it))
            && let Some(used) = self.around.used()
        {
            used.reacted(emoji, false);
        }
        messages.update(cx, |messages, cx| messages.react(id, emoji, cx));
    }

    /// Again for the same one: not any more.
    fn pick_reaction(
        &mut self,
        message: &Arc<Message>,
        at: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = message.id.stored() else { return };
        if let Some(open) = &self.reacting {
            let (picker, is_same) = (open.picker.clone(), open.message == id);
            picker.update(cx, |picker, cx| picker.close(window, cx));
            if is_same {
                return;
            }
        }
        let (known, opener) = (self.around.clone(), Rc::new(Cell::new(at)));
        let picker = cx.new(|cx| EmojiPicker::new(known, opener, window, cx));
        cx.subscribe(&picker, move |this, picker, picked, cx| match picked {
            Picked::Emoji(emoji) => this.picked_reaction(id, emoji, cx),
            // It was made without them.
            Picked::Gif(_) => {}
            Picked::Closed => {
                if this.reacting.take_if(|it| it.picker == picker).is_some() {
                    this.show_reacting(None, cx);
                }
            }
        })
        .detach();
        self.reacting = Some(Reacting { message: id, at, picker });
        self.show_reacting(Some(message.id.clone()), cx);
    }

    /// Until it's gone, the message is marked as the one it's for.
    fn show_reacting(&self, message: Option<Id>, cx: &mut Context<Self>) {
        let list = self.messages.read(cx).list().clone();
        list.update(cx, |list, cx| list.set_reacting(message, cx));
        cx.notify();
    }

    /// One that they've reacted with already stays: that's taken back below the message.
    fn picked_reaction(&self, message: i64, emoji: &str, cx: &mut Context<Self>) {
        let (messages, me) = (&self.messages, self.messages.read(cx).chat().me());
        let Some(of) = messages.read(cx).timeline().find(message) else { return };
        if of.reactions.iter().any(|one| one.by == me && &*one.emoji == emoji) {
            return;
        }
        if let Some(used) = self.around.used() {
            used.reacted(emoji, true);
        }
        messages.update(cx, |messages, cx| messages.react(message, &emoji.into(), cx));
    }

    fn reaction_picker(&self, window: &Window) -> Option<impl IntoElement + use<>> {
        let Reacting { at, picker, .. } = self.reacting.as_ref()?;
        Some(emoji_picker::beside(*at, picker, window))
    }

    /// The bots' commands for a message.
    fn apps(&self, message: &Message, cx: &mut Context<Self>) -> Vec<Entry> {
        let Some(id) = message.id.stored().filter(|_| !message.is_notice()) else {
            return Vec::new();
        };
        let chat = self.messages.read(cx).chat().clone();
        let all = chat.commands();
        // For the next time: they may have changed.
        cx.spawn(async move |_, _| chat.ask_commands(false).await).detach();
        let all = all.iter().flat_map(|all| all.iter()).filter(|one| one.on == On::Message);
        all.map(|one| {
            let (this, command) = (cx.weak_entity(), one.id);
            let item = Item::new(one.name.clone()).hint(called(&one.bot, &*self.around));
            let item = item.on_pick(move |_, cx| {
                // Fails when the chat's been left.
                let _ = this.update(cx, |this, cx| this.run_on(command, id, cx));
            });
            item.into()
        })
        .collect()
    }

    fn run_on(&self, command: i64, message: i64, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| composer.say(None, cx));
        let (chat, language) = (self.messages.read(cx).chat().clone(), cx.language());
        cx.spawn(async move |this, cx| {
            let done = chat.run_on(command, message, language).await;
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, cx| match done {
                Ok(Outcome::Form(form)) => Self::in_window(cx, move |this, window, cx| {
                    bot_form::show(form, this.around.clone(), window, cx);
                }),
                Ok(Outcome::Done) => {}
                Err(why) => {
                    this.composer.update(cx, |composer, cx| composer.say(Some(why.into()), cx));
                }
            });
        })
        .detach();
    }

    fn open_menu(
        &self,
        message: &Arc<Message>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let can_write = !self.messages.read(cx).is_kept();
        let allowed = Allowed::of(message, can_write, &*self.around);
        let allowed = allowed.without_reply(self.closed.is_some());
        let apps = if can_write { self.apps(message, cx) } else { Vec::new() };
        let (this, of) = (cx.weak_entity(), message.clone());
        let entries = allowed.menu(message, &*self.around, at, apps, cx, move |act, cx| {
            let _ = this.update(cx, |this, cx| this.does(of.clone(), act, cx));
        });
        if entries.is_empty() {
            return;
        }
        let label = cx.t("chat.messageMenu.label");
        let menu = cx.new(|cx| Menu::new(label, menu::at(at), entries, window, cx));
        // Until it's gone, one's marked as the one it's of.
        let list = self.messages.read(cx).list().clone();
        list.update(cx, |list, cx| list.set_menu(Some(message.id.clone()), cx));
        let (list, id) = (list.downgrade(), message.id.clone());
        cx.observe_release(&menu, move |_, _, cx| {
            let _ = list.update(cx, |list, cx| list.menu_closed(&id, cx));
        })
        .detach();
        menu::show(menu, window, cx);
    }

    fn edit(&mut self, message: &Arc<Message>, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(id), Some(said)) = (message.id.stored(), message.body.text()) else { return };
        self.composer.update(cx, |composer, cx| composer.stop_replying(cx));
        if let Some(poll) = Poll::read(said) {
            return self.edit_poll(message, id, poll, window, cx);
        }
        if self.editing.as_ref().is_none_or(|editing| editing.message != id) {
            let (around, longest) = (self.around.clone(), self.longest);
            let edit = cx.new(|cx| Edit::new(said, around, longest, window, cx));
            cx.subscribe(&edit, move |this, _, edited, cx| match edited {
                Edited::Save(text) => this.save(id, text.clone(), cx),
                Edited::Cancel => this.stop_editing(id, cx),
            })
            .detach();
            self.show_editing(Some((id, edit.clone().into())), cx);
            self.editing = Some(Editing { message: id, edit, is_saving: false });
        }
        if let Some(Editing { edit, .. }) = &self.editing {
            window.focus(&edit.focus_handle(cx), cx);
        }
    }

    fn edit_poll(
        &mut self,
        message: &Arc<Message>,
        id: i64,
        poll: Poll,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // It may have closed while its menu was open.
        if poll.is_over(Some(message.at), now() / 1000) {
            let closed = cx.t("chat.pane.pollClosedEdit");
            return self.composer.update(cx, |composer, cx| composer.say(Some(closed), cx));
        }
        let all = poll.with_added(&message.reactions, message.by, None);
        let added = all.options.iter().filter(|one| one.added.is_some()).count();
        let (messages, longest) = (self.messages.clone(), self.longest);
        let save = move |poll: Poll, cx: &mut App| {
            let text = poll.text();
            if text.encode_utf16().count() > longest {
                return Task::ready(Err(cx.t("chat.pane.pollTooLong")));
            }
            let of = messages.read(cx).timeline().find(id).cloned();
            let Some(of) = of else { return Task::ready(Ok(())) };
            let saved = messages.update(cx, |messages, cx| messages.edit(of, text, cx));
            cx.spawn(async move |cx| {
                let saved = saved.await;
                saved.map_err(|why| cx.update(|cx| Problem::chat(&why, cx.language()).text.into()))
            })
        };
        show_poll_dialog(Some((poll, added)), self.around.clone(), save, window, cx);
    }

    fn show_editing(&self, editing: Option<(i64, AnyView)>, cx: &mut Context<Self>) {
        let list = self.messages.read(cx).list().clone();
        list.update(cx, |list, cx| list.set_editing(editing, cx));
    }

    fn save(&mut self, message: i64, text: String, cx: &mut Context<Self>) {
        let of = self.messages.read(cx).timeline().find(message).cloned();
        let (Some(editing), Some(of)) = (&mut self.editing, of) else { return };
        if editing.message != message || std::mem::replace(&mut editing.is_saving, true) {
            return;
        }
        let saved = self.messages.update(cx, |messages, cx| messages.edit(of, text, cx));
        cx.spawn(async move |this, cx| {
            let saved = saved.await;
            // Fails when the chat's been left.
            let _ = this.update(cx, |this, cx| match saved {
                Ok(()) => this.stop_editing(message, cx),
                Err(trouble) => {
                    if let Some(editing) = &mut this.editing {
                        editing.is_saving = false;
                    }
                    this.went_wrong(&trouble, cx);
                }
            });
        })
        .detach();
    }

    fn stop_editing(&mut self, message: i64, cx: &mut Context<Self>) {
        // Another one may be edited by now.
        let Some(Editing { edit, .. }) = self.editing.take_if(|it| it.message == message) else {
            return;
        };
        self.show_editing(None, cx);
        // Whoever wrote there goes on in the composer.
        let composer = self.composer.clone();
        let id = cx.entity_id();
        cx.defer(move |cx| {
            cx.with_window(id, |window, cx| {
                if edit.focus_handle(cx).contains_focused(window, cx) {
                    window.focus(&composer.focus_handle(cx), cx);
                }
            });
        });
    }

    fn went_wrong(&self, trouble: &Trouble, cx: &mut Context<Self>) {
        let why = Problem::chat(trouble, cx.language()).text;
        self.composer.update(cx, |composer, cx| composer.say(Some(why.into()), cx));
    }

    fn pin(&self, message: &Message, cx: &mut Context<Self>) {
        let Some(id) = message.id.stored() else { return };
        let is_pinned = message.pin.is_some();
        let pinned = self.messages.update(cx, |chat, cx| chat.set_pinned(id, !is_pinned, cx));
        cx.spawn(async move |_, cx| {
            let Err(trouble) = pinned.await else { return };
            cx.update(|cx| {
                let failed =
                    if is_pinned { "chat.pane.unpinFailed" } else { "chat.pane.pinFailed" };
                let title = cx.t(failed);
                toast::error(title, Problem::chat(&trouble, cx.language()), cx);
            });
        })
        .detach();
    }

    fn delete(
        &self,
        message: &Arc<Message>,
        asks: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Id::Unsent(_) = message.id {
            // Nothing's lost that the server has.
            return self.messages.update(cx, |chat, cx| chat.unsent_pressed(message, false, cx));
        }
        let Some(id) = message.id.stored() else { return };
        if !asks {
            let gone = self.messages.update(cx, |chat, cx| chat.delete(id, cx));
            return cx
                .spawn(async move |this, cx| {
                    if let Err(trouble) = gone.await {
                        // Fails when the chat's been left.
                        let _ = this.update(cx, |this, cx| this.went_wrong(&trouble, cx));
                    }
                })
                .detach();
        }
        let doomed = Doomed { message: message.clone(), around: self.around.clone() };
        let question = Question::new(
            cx.t("chat.deleteMessage.title"),
            cx.t("chat.deleteMessage.confirm"),
            cx.t("common.delete"),
        );
        let question = question.more(cx.new(|_| doomed).into()).ready();
        let messages = self.messages.clone();
        let does = move |_: &mut Window, cx: &mut App| {
            let gone = messages.update(cx, |chat, cx| chat.delete(id, cx));
            cx.spawn(async move |cx| {
                let gone = gone.await;
                gone.map_err(|why| cx.update(|cx| Problem::chat(&why, cx.language()).text.into()))
            })
        };
        ask(question, does, window, cx);
    }

    fn remove_previews(
        &self,
        message: &Message,
        asks: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = message.id.stored() else { return };
        if !asks {
            let gone = self.messages.update(cx, |chat, cx| chat.remove_previews(id, cx));
            return cx
                .spawn(async move |_, cx| {
                    let Err(trouble) = gone.await else { return };
                    cx.update(|cx| {
                        let title = cx.t("chat.pane.removePreviewsFailed");
                        toast::error(title, Problem::chat(&trouble, cx.language()), cx);
                    });
                })
                .detach();
        }
        let question = Question::new(
            cx.t("chat.removePreviews.title"),
            cx.t("chat.removePreviews.confirm"),
            cx.t("common.remove"),
        );
        let question = question.more(cx.new(|_| Hint("chat.removePreviews.shiftTip")).into());
        let messages = self.messages.clone();
        let does = move |_: &mut Window, cx: &mut App| {
            let gone = messages.update(cx, |chat, cx| chat.remove_previews(id, cx));
            cx.spawn(async move |cx| {
                let gone = gone.await;
                gone.map_err(|why| cx.update(|cx| Problem::chat(&why, cx.language()).text.into()))
            })
        };
        ask(question.ready(), does, window, cx);
    }

    fn changed(&mut self, messages: Entity<OpenChat>, cx: &mut Context<Self>) {
        let timeline = messages.read(cx).timeline();
        let is_older = timeline.has_newer();
        let all = timeline.messages().iter();
        let newest = all.filter_map(|one| Some((one.id.stored()?, one.by))).max();
        if std::mem::replace(&mut self.is_older, is_older) != is_older {
            cx.notify();
        }
        let Some((id, by)) = newest.filter(|_| !is_older) else { return };
        if self.newest.replace(id) != Some(id) {
            self.typing.update(cx, |typing, cx| typing.stopped(by, cx));
        }
        cx.notify();
    }

    /// Under what's shown when somebody was brought far back, and the way back (`.jump-to-present`).
    fn is_not_present(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let back = Button::new("to-present", cx.t("chat.pane.jumpToPresent"))
            .kind(Kind::Link)
            .size(Size::Bare)
            .called("to-present")
            .on_press(cx.listener(|this, _, _, cx| {
                this.messages.update(cx, |messages, _| messages.to_present());
            }));
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .mx(px(16.))
            .py(px(4.))
            .px(px(10.))
            .rounded_t(px(RADIUS_MD))
            .bg(colour(colours.bg_elevated))
            .text_size(px(TEXT_SM))
            .line_height(gpui::relative(1.5))
            .text_color(colour(colours.fg_muted))
            .child(text(cx.t("chat.pane.viewingOlder")))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(back))
    }

    /// Not while there's something else to answer, or nothing can be written.
    fn takes_files(&self, window: &Window, cx: &App) -> bool {
        let frame = window.root::<Frame>().flatten();
        !self.around.is_text_only()
            && self.why_closed(cx).is_none()
            && !frame.is_some_and(|frame| frame.read(cx).has_dialog())
    }

    fn dragged_over(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.is_dropping && self.takes_files(window, cx) {
            self.is_dropping = true;
            cx.notify();
        }
    }

    fn dropped(&mut self, paths: &ExternalPaths, window: &Window, cx: &mut Context<Self>) {
        self.is_dropping = false;
        cx.notify();
        if self.takes_files(window, cx) {
            let paths = paths.paths().to_vec();
            self.composer.update(cx, |composer, cx| composer.attach_files(paths, cx));
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        // Whoever picked one with Shift held writes again.
        if let Some(open) = &self.reacting {
            open.picker.clone().update(cx, |picker, cx| picker.close(window, cx));
            return cx.stop_propagation();
        }
        let composer = &self.composer;
        if composer.update(cx, |it, cx| it.close_picker(window, cx) || it.stop_replying(cx)) {
            cx.stop_propagation();
        }
    }
}

impl Render for ChatPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        // They may have been dragged out again.
        self.is_dropping &= cx.has_active_drag();
        let over = self.is_dropping.then(|| {
            let name = self.composer.read(cx).name().clone();
            let over = drop_here(&name, colours, window, cx);
            div().absolute().child(over)
        });
        // Not drawn again whenever something's typed or somebody else is typing.
        let messages = cached(self.messages.clone());
        let closed = self.why_closed(cx);
        let is_closed = closed.is_some();
        self.keep_keyboard(is_closed, window, cx);
        let under = if let Some(why) = closed {
            div()
                .id("closed")
                .role(Role::Status)
                .aria_label(why.clone())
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
                .child(text(why))
                .into_any_element()
        } else {
            self.composer.clone().into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(is_closed, |it| it.track_focus(&self.focus))
            .on_key_down(cx.listener(Self::key))
            // Wherever the keyboard is.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape"
                    && this.composer.update(cx, |it, cx| it.delete_recording(cx))
                {
                    cx.stop_propagation();
                }
            }))
            .on_drag_move(cx.listener(|this, _: &DragMoveEvent<ExternalPaths>, window, cx| {
                this.dragged_over(window, cx);
            }))
            .on_drop(cx.listener(|this, paths, window, cx| this.dropped(paths, window, cx)))
            .children(over)
            .child(div().relative().flex_1().min_h_0().child(messages).child(self.typing.clone()))
            .children(self.is_older.then(|| self.is_not_present(cx)))
            .child(under)
            .children(self.reaction_picker(window))
    }
}

/// The message that's to be deleted, as far as there's room for it.
struct Doomed {
    message: Arc<Message>,
    around: Rc<dyn Around>,
}

impl Render for Doomed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (colours, by) = (cx.colours(), self.message.by.to_string());
        let name = self.around.person(&by).unwrap_or_else(|| (*self.message.by_name).to_owned());
        let shade = self.around.shade(&by).unwrap_or(colours.fg);
        let said = self.message.body.text().map_or("", |text| text);
        let said = shortened(said, &*self.around, &cx.dates(), cx.language(), now());
        let message = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .mb(px(12.))
            .px(px(10.))
            .py(px(8.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(6.))
            .bg(colour(colours.bg_subtle))
            .shadow(vec![falls(colours.shadow, 1., 3.)])
            .child(div().font_weight(FontWeight::BOLD).text_color(colour(shade)).child(text(name)))
            .child(div().line_clamp(4).child(text(said)));
        div().child(message).child(hint("chat.deleteMessage.shiftTip", cx))
    }
}

/// Under a question: how it's done without one.
struct Hint(&'static str);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        hint(self.0, cx)
    }
}

fn hint(says: &'static str, cx: &App) -> Div {
    let muted = colour(cx.colours().fg_muted);
    div().mb(px(16.)).text_color(muted).child(text(cx.t(says)))
}
