//! A thread that's open, beside its channel or in its place (`ThreadPane.jsx`): its name and what can be done with it over
//! what's written in it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ClipboardItem, Context, DismissEvent, Div, Entity, FocusHandle, Focusable,
    FontWeight, Pixels, Render, Role, SharedString, Stateful, Subscription, Task, Window, div,
    prelude::*, px, relative,
};
use voicaw_client::chat::Message;
use voicaw_client::guilds::{Thread, archive_thread, delete_thread, follow_thread};
use voicaw_client::pages::Route;
use voicaw_client::permissions::Permissions;
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::HEADER_HEIGHT;

use super::rename;
use super::start::ThreadStart;
use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::dialog::{Question, ask};
use crate::guild_menus::copy_id;
use crate::home::Home;
use crate::look::Looks;
use crate::menu::{self, Entry, Item, Menu, Picked};
use crate::named::Named;
use crate::pages::Pages;
use crate::session::Sessions;
use crate::talk::Talk;
use crate::talk::panel::sign_button;
use crate::ui::{TEXT, colour, icon, placed, text, tip, trouble};

/// Of a button in its header.
const SIDE: f32 = 30.;

pub struct ThreadPane {
    home: Entity<Home>,
    sessions: Entity<Sessions>,
    guild: i64,
    channel: i64,
    id: i64,
    /// In its channel's place.
    is_full: bool,
    /// None until it's come.
    thread: Option<Thread>,
    /// What it was started from.
    started_from: Option<Arc<Message>>,
    loading: Option<Task<()>>,
    talk: Option<(Talk, Entity<ThreadStart>)>,
    longest: usize,
    trouble: Option<SharedString>,
    acting: Option<Task<()>>,
    /// Where the button of its menu is, and that while it's open.
    more: Rc<Cell<Bounds<Pixels>>>,
    menu: Option<Subscription>,
    /// While there's no chat.
    focus: FocusHandle,
}

impl ThreadPane {
    pub fn new(
        home: Entity<Home>,
        (guild, channel, id): (i64, i64, i64),
        is_full: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe_in(&home, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.observe_in(&sessions, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.subscribe_in(&home, window, |this, _, news: &Rc<News>, window, cx| {
            this.hear(news, window, cx);
        })
        .detach();
        let mut this = Self {
            home,
            sessions,
            guild,
            channel,
            id,
            is_full,
            thread: None,
            started_from: None,
            loading: None,
            talk: None,
            longest: 0,
            trouble: None,
            acting: None,
            more: Rc::default(),
            menu: None,
            focus: cx.focus_handle(),
        };
        this.look(window, cx);
        this
    }

    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn set_full(&mut self, is_full: bool, cx: &mut Context<Self>) {
        self.is_full = is_full;
        cx.notify();
    }

    /// The channel's name, and what may be done in its threads.
    fn parent(&self, cx: &App) -> Option<(String, Permissions)> {
        let guilds = self.home.read(cx).guilds();
        let channel = guilds.layout(self.guild)?.channel(self.channel)?;
        Some((channel.name.clone(), channel.my_permissions.in_thread()))
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chats) = self.home.read(cx).chats().map(|opened| opened.chats.clone()) else {
            return;
        };
        let id = self.id;
        self.loading = Some(cx.spawn_in(window, async move |this, cx| {
            let came = chats.thread(id).await;
            // It may have been closed meanwhile.
            let _ = this.update_in(cx, |this, window, cx| {
                match came {
                    Ok((thread, started_from)) => {
                        (this.thread, this.started_from) =
                            (Some(thread), started_from.map(Arc::new));
                    }
                    Err(why) => {
                        this.trouble = Some(Problem::chat(&why, cx.language()).text.into());
                    }
                }
                this.look(window, cx);
            });
        }));
    }

    /// Something's different: the thread, what may be done there, who's called what, or what this device has.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.loading.is_none() {
            self.load(window, cx);
        }
        let config = self.sessions.read(cx).shared_config();
        let Some(chats) = self.home.read(cx).chats().map(|opened| opened.chats.clone()) else {
            self.talk = None;
            return;
        };
        let (Some(thread), Some((_, may))) = (self.thread.clone(), self.parent(cx)) else { return };
        let name = SharedString::from(thread.name.clone());
        if self.talk.is_none() || self.longest != config.longest_message {
            self.longest = config.longest_message;
            let of = Route::thread(self.guild, self.channel, self.id, false);
            let (chat, empty) = (chats.channel(self.id), "guilds.threads.pane.empty");
            let talk = Talk::new(&self.home, of, chat, name.clone(), empty, window, cx);
            self.talk = talk.map(|talk| {
                let (from, known) = (self.started_from.clone(), talk.known().clone());
                let start = cx.new(|cx| ThreadStart::new(thread.clone(), from, known, cx));
                talk.set_start(&start, window, cx);
                (talk, start)
            });
        }
        let Some((talk, start)) = &self.talk else { return };
        talk.set_config(&config);
        let closed =
            (!may.has(Permissions::SEND_MESSAGES)).then(|| cx.t("guilds.threads.pane.cantSend"));
        talk.faces_changed(name, closed, cx);
        start.update(cx, |start, cx| start.set(&thread, cx));
    }

    fn hear(&mut self, news: &Rc<News>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((talk, _)) = &self.talk {
            talk.hear(news, cx);
        }
        let News::Event { kind, body } = &**news else { return };
        match kind.as_str() {
            "guild_thread_update" => {
                let Some(new) = Thread::told(body) else { return };
                if let Some(thread) = self.thread.as_mut().filter(|thread| thread.id == new.id) {
                    *thread = Thread { joined: thread.joined, ..new };
                    self.look(window, cx);
                }
            }
            "guild_thread_member" if body["threadId"] == self.id => {
                if let Some(thread) = &mut self.thread {
                    thread.joined = body["joined"] == true;
                    cx.notify();
                }
            }
            "guild_thread_delete" if body["threadId"] == self.id => self.close(cx),
            _ => {}
        }
    }

    /// Unless somebody's elsewhere by now.
    fn turn(&self, to: Route, cx: &mut Context<Self>) {
        let id = self.id;
        Pages::of(cx).update(cx, |pages, cx| {
            if matches!(pages.now(), Some(Route::Guild { thread: Some(it), .. }) if *it == id) {
                pages.replace(to, cx);
            }
        });
    }

    fn close(&self, cx: &mut Context<Self>) {
        self.turn(Route::guild(self.guild, Some(self.channel)), cx);
    }

    /// Everybody's told what came of it, and so is this. If it can't be, it says why.
    fn act(&mut self, doing: Picked, cx: &mut Context<Self>) {
        self.trouble = None;
        self.acting = Some(cx.spawn(async move |this, cx| {
            let done = doing.await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.trouble = done.err();
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn follow(&mut self, follows: bool, cx: &mut Context<Self>) {
        let id = self.id;
        let doing = Home::ask_there(
            async move |it| follow_thread(&it, id, follows).await,
            |_, (), _| {},
            cx,
        );
        self.act(doing, cx);
    }

    fn archive(&mut self, is_archived: bool, cx: &mut Context<Self>) {
        let id = self.id;
        let ask = async move |server| archive_thread(&server, id, is_archived).await;
        let doing = Home::ask_there(ask, |_, _, _| {}, cx);
        self.act(doing, cx);
    }

    fn ask_to_delete(&self, name: &str, window: &mut Window, cx: &mut App) {
        let (id, title) = (self.id, cx.t("guilds.threads.pane.deleteTitle"));
        let message = cx.t_with("guilds.threads.pane.deleteMessage", &[("name", &name)]);
        let delete = move |_: &mut Window, cx: &mut App| {
            Home::ask_there(async move |it| delete_thread(&it, id).await, |_, (), _| {}, cx)
        };
        ask(Question::new(title.clone(), message, title), delete, window, cx);
    }

    /// What can be done with it.
    fn entries(&self, thread: &Thread, may: Permissions, cx: &mut Context<Self>) -> Vec<Entry> {
        type Does = fn(&mut ThreadPane, &mut Window, &mut Context<ThreadPane>);
        let this = cx.weak_entity();
        let one = |says: &'static str, path, does: Does| {
            let this = this.clone();
            Item::new(cx.t(says)).icon(path).on_pick(move |window, cx| {
                // Fails when it's been closed.
                let _ = this.update(cx, |this, cx| does(this, window, cx));
            })
        };
        let can_manage = may.has(Permissions::MANAGE_MESSAGES);
        let is_theirs = thread.owner_id == Some(self.home.read(cx).directory().me()) || can_manage;
        let may_write = may.has(Permissions::SEND_MESSAGES) || can_manage;
        let mut all: Vec<Entry> = Vec::new();
        all.push(if thread.joined {
            let leave = one("guilds.threads.pane.leave", icon::RIGHT_FROM_BRACKET, |it, _, cx| {
                it.follow(false, cx);
            });
            leave.hint(cx.t("guilds.threads.pane.leaveHint")).into()
        } else {
            let join = one("guilds.threads.pane.joinThread", icon::USER_PLUS, |it, _, cx| {
                it.follow(true, cx);
            });
            join.hint(cx.t("guilds.threads.pane.joinHint")).into()
        });
        if is_theirs {
            let named = |it: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if let Some(thread) = &it.thread {
                    rename(thread, window, cx);
                }
            };
            all.push(one("guilds.threads.pane.rename", icon::PEN_TO_SQUARE, named).into());
        }
        if thread.archived && may_write {
            let back = one("guilds.threads.pane.unarchive", icon::BOX_OPEN, |it, _, cx| {
                it.archive(false, cx);
            });
            all.push(back.into());
        } else if !thread.archived && is_theirs {
            let away = one("guilds.threads.pane.archive", icon::BOX_ARCHIVE, |it, _, cx| {
                it.archive(true, cx);
            });
            all.push(away.into());
        }
        let link = one("guilds.threads.pane.copyLink", icon::LINK, |it, _, cx| {
            let server = it.sessions.read(cx).server().cloned();
            if let Some(server) = server {
                let channel = server.place().channel_link(it.guild, it.channel);
                let link = format!("{channel}?thread={}", it.id);
                cx.write_to_clipboard(ClipboardItem::new_string(link));
            }
        });
        all.extend([link.into(), copy_id("common.copyId.thread", self.id, cx).into()]);
        if can_manage {
            let delete = one("guilds.threads.pane.deleteThread", icon::TRASH, |it, window, cx| {
                if let Some(name) = it.thread.as_ref().map(|thread| thread.name.clone()) {
                    it.ask_to_delete(&name, window, cx);
                }
            });
            all.extend([Entry::Line, delete.danger().into()]);
        }
        all
    }

    fn show_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(thread), Some((_, may))) = (self.thread.clone(), self.parent(cx)) else { return };
        let (entries, at) = (self.entries(&thread, may, cx), self.more.get());
        let label = cx.t("guilds.threads.pane.options");
        let menu = cx.new(|cx| Menu::new(label, at, entries, window, cx));
        self.menu = Some(cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        }));
        menu::show(menu, window, cx);
        cx.notify();
    }

    /// Which channel it's in, and in its place the way back there.
    fn under_name(
        &self,
        parent: &str,
        is_archived: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let says = match is_archived {
            true => "guilds.threads.pane.channelArchived",
            false => "guilds.threads.pane.channel",
        };
        let words = cx.t_with(says, &[("name", &parent)]);
        let it = div()
            .id("parent")
            .named("thread-parent")
            .max_w_full()
            .truncate()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(colour(colours.fg_muted));
        if !self.is_full {
            return it.child(text(words));
        }
        let focus = own_focus("parent".into(), window, cx).tab_stop(true);
        let back = cx.t_with("guilds.threads.pane.back", &[("name", &parent)]);
        let over = colour(colours.fg);
        it.role(Role::Button)
            .aria_label(back.clone())
            .tooltip(tip(back))
            .track_focus(&focus)
            .cursor_pointer()
            .hover(move |it| it.text_color(over).underline())
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
            .child(text(words))
            .children(ring(&focus, 2., 0., window, cx))
    }

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let thread = self.thread.as_ref();
        let name = SharedString::from(thread.map_or_else(String::new, |it| it.name.clone()));
        let parent = self.parent(cx).map(|(name, _)| name).unwrap_or_default();
        let is_archived = thread.is_some_and(|thread| thread.archived);
        let sign = icon(icon::COMMENTS).size(px(TEXT * icon::wide(icon::COMMENTS)));
        let sign = sign.text_color(colour(colours.fg_muted));
        // As wide as every icon's box.
        let sign = div().flex_none().w(px(TEXT * 1.25)).flex().justify_center().child(sign);
        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_start()
            .child(
                div()
                    .id("name")
                    .named("thread-title")
                    .role(Role::Heading)
                    .aria_level(5)
                    .aria_label(name.clone())
                    .max_w_full()
                    .truncate()
                    .text_size(px(15.))
                    .line_height(px(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(name)),
            )
            .child(self.under_name(&parent, is_archived, window, cx));
        let join = thread.is_some_and(|thread| !thread.joined).then(|| {
            Button::new("join-thread", cx.t("guilds.threads.pane.join"))
                .kind(Kind::Secondary)
                .size(Size::Small)
                .called("join-thread")
                .on_press(cx.listener(|this, _, _, cx| this.follow(true, cx)))
        });
        let more = thread.is_some().then(|| {
            let label = cx.t("guilds.threads.pane.options");
            let press = cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                this.show_menu(window, cx);
            });
            let is_open = self.menu.is_some();
            let sign = ("thread-menu", icon::ELLIPSIS);
            let more = sign_button(sign, (label, None), SIDE, press, window, cx);
            more.named("thread-menu")
                .when(is_open, |it| it.bg(colour(colours.bg_hover)))
                .child(placed(&self.more))
        });
        let (path, says) = match self.is_full {
            true => (icon::DOWN_LEFT_AND_UP_RIGHT_TO_CENTER, "guilds.threads.pane.sideView"),
            false => (icon::UP_RIGHT_AND_DOWN_LEFT_FROM_CENTER, "guilds.threads.pane.fullView"),
        };
        let resize = cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
            this.turn(Route::thread(this.guild, this.channel, this.id, !this.is_full), cx);
        });
        let says = cx.t(says);
        let labels = (says.clone(), Some(says));
        let resize = sign_button(("thread-full", path), labels, SIDE, resize, window, cx);
        let close = cx.listener(|this, _: &gpui::ClickEvent, _, cx| this.close(cx));
        let labels = (cx.t("guilds.threads.pane.close"), Some(cx.t("common.close")));
        let close = sign_button(("close-thread", icon::XMARK), labels, SIDE, close, window, cx);
        div()
            .flex_none()
            .min_h(px(HEADER_HEIGHT))
            .px(px(10.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .child(sign)
            .child(title)
            .children(join)
            .children(more)
            .child(resize.named("thread-full"))
            .child(close.named("close-thread"))
    }
}

impl Focusable for ThreadPane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.talk.as_ref().map_or_else(|| self.focus.clone(), |(talk, _)| talk.focus_handle(cx))
    }
}

impl Render for ThreadPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let header = self.header(window, cx);
        let why = self.trouble.clone().map(|why| {
            div().flex_none().mx(px(12.)).my(px(6.)).child(trouble(why, cx).named("thread-trouble"))
        });
        let archived = self.thread.as_ref().filter(|thread| thread.archived).map(|_| {
            let may_write =
                self.parent(cx).is_some_and(|(_, may)| may.has(Permissions::SEND_MESSAGES));
            let words = cx.t(match may_write {
                true => "guilds.threads.pane.archivedCanSend",
                false => "guilds.threads.pane.archived",
            });
            div()
                .id("archived")
                .named("thread-archived")
                .role(Role::Status)
                .aria_label(words.clone())
                .flex_none()
                .px(px(14.))
                .py(px(6.))
                .border_b_1()
                .border_color(colour(colours.border_dark))
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(colour(colours.fg_muted))
                .child(text(words))
        });
        let inside = self.talk.as_ref().map(|(talk, _)| talk.pane().clone());
        div()
            .id("thread-pane")
            .named("thread-pane")
            .role(Role::Complementary)
            .aria_label(cx.t("guilds.threads.pane.label"))
            .h_full()
            .flex()
            .flex_col()
            .when(self.talk.is_none(), |it| it.track_focus(&self.focus))
            .map(|it| {
                if self.is_full {
                    return it.flex_1().min_w_0();
                }
                it.flex_none()
                    .w(relative(0.45))
                    .max_w(px(420.))
                    .min_w(px(300.))
                    .bg(colour(colours.bg_subtle))
                    .border_l_1()
                    .border_color(colour(colours.border_dark))
            })
            .child(header)
            .children(why)
            .children(archived)
            .child(div().flex_1().min_h_0().children(inside))
    }
}
