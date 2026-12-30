//! The chat with somebody, or one's own notes: who it's with, and what was said (`Dm.jsx`, `Notes.jsx`,
//! `ContactKeyWarning.jsx`).

mod around;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, Render, Role,
    SharedString, Stateful, Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::chat::{Chat, Message, Onward, Person, Trouble, Trust};
use voicaw_client::directory::Status;
use voicaw_client::pages::Route;
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::{HEADER_HEIGHT, RADIUS_MD, TEXT_LG};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{Button, Kind, Size};
use crate::chat_pane::ChatPane;
use crate::failed::Failed;
use crate::form::open_link;
use crate::forward::{self, Picture, Place, forward};
use crate::home::Home;
use crate::look::Looks;
use crate::message_text::Target;
use crate::messages::Told;
use crate::named::Named;
use crate::notices::NoRecoveryCode;
use crate::pages::go;
use crate::presence::{Behind, Mark, Signed, sign_of, status_words, with_sign};
use crate::report_dialog::{self, show_report_dialog};
use crate::safety::set_blocked;
use crate::session::Sessions;
use crate::ui::{TEXT, colour, icon, text};

use around::Between;

const PICTURE: f32 = 24.;

pub struct Direct {
    home: Entity<Home>,
    sessions: Entity<Sessions>,
    /// None for one's own notes.
    person: Option<i64>,
    now: Now,
    /// What it's opened with, or being opened.
    with: Option<With>,
    opening: Option<Task<()>>,
    around: Option<Rc<Between>>,
    /// How everybody looked when it was last drawn (`Directory::faces`).
    faces: u64,
    no_code: Entity<NoRecoveryCode>,
    /// While there's no chat.
    focus: FocusHandle,
}

enum Now {
    /// For a moment.
    Nothing,
    Open(Entity<ChatPane>),
    /// Their keys can't be trusted so far.
    Refused(Trust),
    Failed(Entity<Failed>),
}

struct With {
    /// Their keys may become others.
    person: Option<Person>,
    /// How long a message may be.
    longest: usize,
}

impl With {
    fn is_as(&self, other: &Self) -> bool {
        let is_same = match (&self.person, &other.person) {
            (Some(one), Some(other)) => one.has_keys_of(other),
            (None, None) => true,
            _ => false,
        };
        is_same && self.longest == other.longest
    }
}

impl Direct {
    pub fn new(
        home: Entity<Home>,
        person: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe_in(&home, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.observe_in(&sessions, window, |this, _, window, cx| this.look(window, cx)).detach();
        cx.subscribe(&home, |this, _, news: &Rc<News>, cx| {
            if let Now::Open(pane) = &this.now {
                pane.update(cx, |pane, cx| pane.told(news, cx));
            }
        })
        .detach();
        let mut this = Self {
            home,
            sessions,
            person,
            now: Now::Nothing,
            with: None,
            opening: None,
            around: None,
            faces: 0,
            no_code: cx.new(NoRecoveryCode::new),
            focus: cx.focus_handle(),
        };
        this.look(window, cx);
        this
    }

    fn name(&self, cx: &App) -> SharedString {
        let Some(person) = self.person else { return cx.t("chat.notes.title") };
        let name = self.home.read(cx).directory().name(person).to_owned();
        if name.is_empty() { cx.t("chat.composer.fallbackName") } else { name.into() }
    }

    /// Why nothing can be written to them.
    fn closed(&self, cx: &App) -> Option<SharedString> {
        let person = self.person?;
        let directory = self.home.read(cx).directory();
        if directory.profile(person).is_some_and(|it| it.deleted_at.is_some()) {
            return Some(cx.t("chat.dm.accountDeleted"));
        }
        let is_blocked = directory.is_blocked(person);
        drop(directory);
        is_blocked.then(|| cx.t_with("chat.blocked.youBlocked", &[("name", &self.name(cx))]))
    }

    /// Something's different: who there is, how they are, or what this device has.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let (config, home) = (self.sessions.read(cx).shared_config(), self.home.read(cx));
        if home.chats().is_none() {
            // Nothing can be kept on this device, so there are no chats either.
            if matches!(self.now, Now::Nothing)
                && let Some(trouble @ Trouble::Device(_)) = home.trouble()
            {
                let problem = Problem::chat(trouble, cx.language());
                self.failed(problem, window, cx);
            }
            return;
        }
        let person = match self.person {
            Some(id) => match home.directory().person(id) {
                Some(person) => Some(person.clone()),
                None => return,
            },
            None => None,
        };
        let faces = home.directory().faces();
        let with = With { person, longest: config.longest_message };
        if self.with.as_ref().is_none_or(|before| !before.is_as(&with)) {
            self.with = Some(with);
            self.open(window, cx);
        }
        let has_other_files = self.around.as_ref().is_some_and(|around| {
            let before = around.config.replace(config.clone());
            before.s3_endpoint != config.s3_endpoint
        });
        if std::mem::replace(&mut self.faces, faces) != faces || has_other_files {
            self.faces_changed(cx);
        }
    }

    fn faces_changed(&self, cx: &mut Context<Self>) {
        let (Now::Open(pane), Some(around)) = (&self.now, &self.around) else { return };
        let (name, closed) = (self.name(cx), self.closed(cx));
        around.label.replace(cx.t_with("chat.composer.messagePlaceholder", &[("name", &name)]));
        pane.update(cx, |pane, cx| {
            pane.faces_changed(name, cx);
            pane.set_closed(closed, cx);
        });
    }

    /// With the keys that they have now.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chats) = self.home.read(cx).chats().map(|opened| opened.chats.clone()) else {
            return;
        };
        self.now = Now::Nothing;
        let person = self.with.as_ref().and_then(|with| with.person.clone());
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let chat = match person {
                Some(person) => chats.direct(person).await,
                None => chats.notes().map(Ok),
            };
            // Fails when it's just been left.
            let _ = this.update_in(cx, |this, window, cx| this.opened(chat, window, cx));
        }));
    }

    fn opened(
        &mut self,
        chat: Result<Result<Chat, Trust>, Trouble>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.opening = None;
        cx.notify();
        let chat = match chat {
            Ok(Ok(chat)) => chat,
            Ok(Err(trust)) => return self.now = Now::Refused(trust),
            Err(trouble) => {
                return self.failed(Problem::chat(&trouble, cx.language()), window, cx);
            }
        };
        let (home, sessions) = (self.home.read(cx), self.sessions.read(cx));
        let (Some(opened), Some(server)) = (home.chats(), sessions.server()) else { return };
        let config = sessions.shared_config();
        let longest = config.longest_message;
        let around = Rc::new(Between {
            directory: home.shared_directory(),
            with: self.person.unwrap_or(chat.me()),
            place: server.place().clone(),
            used: opened.used.clone(),
            gifs: opened.gifs.clone(),
            config: RefCell::new(config),
            label: RefCell::default(),
        });
        self.around = Some(around.clone());
        let empty = if self.person.is_some() { "chat.pane.empty" } else { "chat.notes.empty" };
        let empty = move |cx: &App| cx.t(empty);
        let name = self.name(cx);
        let pane = cx.new(|cx| ChatPane::new(chat, around, name, empty, longest, window, cx));
        cx.subscribe_in(&pane, window, |this, _, told, window, cx| this.told(told, window, cx))
            .detach();
        self.now = Now::Open(pane);
        self.faces_changed(cx);
    }

    fn failed(&mut self, problem: Problem, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let failed = cx.new(|cx| {
            Failed::pane(problem, window, cx).title(cx.t("errors.titles.loadMessages")).on_retry(
                move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.open(window, cx));
                },
            )
        });
        self.now = Now::Failed(failed);
    }

    fn told(&mut self, told: &Told, window: &mut Window, cx: &mut Context<Self>) {
        match told {
            Told::Read => {
                if let Some(person) = self.person {
                    let read = Route::Direct(person);
                    self.home.update(cx, |home, cx| home.change(|it| it.read(&read), cx));
                }
            }
            Told::Forward(what) => self.forward(what, window, cx),
            Told::Report(message) => self.report(message, window, cx),
            Told::Pressed(_, Target::Link(link)) => open_link(&link.address, cx),
            Told::Pressed(_, Target::Page(path)) => self.go_to(path, cx),
            // Cards of people, pictures, documents and what's pinned aren't there yet; the chat has done the rest.
            _ => {}
        }
    }

    /// `path`: of the app's own pages, as a link has it.
    fn go_to(&self, path: &str, cx: &mut Context<Self>) {
        if path.trim_end_matches('/') == "/dm" {
            let first = self.home.read(cx).directory().first();
            return go(first, cx);
        }
        match (Route::read(path), &self.around) {
            (Some(route), _) => go(route, cx),
            // It's only in today's app so far.
            (None, Some(around)) => {
                let origin = around.place.api().origin().ascii_serialization();
                open_link(&format!("{origin}{path}"), cx);
            }
            (None, None) => {}
        }
    }

    fn forward(&self, what: &Onward, window: &mut Window, cx: &mut Context<Self>) {
        let home = self.home.read(cx);
        let (Some(opened), Some(around)) = (home.chats(), &self.around) else { return };
        let (chats, store) = (opened.chats.clone(), around.config.borrow().s3_endpoint.clone());
        let directory = home.directory();
        let mut all = vec![Route::Notes];
        all.extend(directory.destinations());
        let place = |route: &Route| {
            let (name, username, picture) = match route {
                Route::Direct(id) => {
                    let profile = directory.profile(*id)?;
                    let face = home.picture(*id, forward::PICTURE, &store);
                    let username = Some(profile.username.clone());
                    (profile.name().to_owned().into(), username, Picture::Person(*id, face))
                }
                Route::Group(id) => {
                    let group = directory.group(id)?;
                    let face = home.group_picture(id, forward::PICTURE);
                    let name = directory.group_title(group, cx.language()).into();
                    (name, None, Picture::Group(face, group.members.len()))
                }
                _ => (cx.t("chat.notes.title"), None, Picture::Notes),
            };
            Some(Place { chat: home.chat_of(route)?, name, username, guild: None, picture })
        };
        let places = all.iter().filter_map(place).collect();
        let routes: Vec<_> =
            all.iter().filter_map(|it| Some((home.chat_of(it)?, it.clone()))).collect();
        drop(directory);
        let pick = move |chat: &str, what: Onward, _: &mut Window, cx: &mut App| {
            let route = routes.iter().find(|(id, _)| id == chat);
            let Some((_, route)) = route else { return };
            chats.set_onward(chat, Some(what));
            go(route.clone(), cx);
        };
        forward(what.clone(), true, &**around, places, pick, window, cx);
    }

    /// To whoever runs the server.
    fn report(&self, message: &Message, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = message.id.stored() else { return };
        let text = message.body.text().cloned().unwrap_or_default();
        let target = report_dialog::Target::Direct { message: id, by: message.by, text };
        let name = self.home.read(cx).directory().name(message.by).to_owned();
        show_report_dialog(target, name, window, cx);
    }

    /// The key they have now is used from here on.
    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let person = self.with.as_ref().and_then(|with| with.person.clone());
        let chats = self.home.read(cx).chats().map(|opened| opened.chats.clone());
        let (Some(person), Some(chats)) = (person, chats) else { return };
        let accepting =
            cx.background_spawn(async move { chats.contacts().accept(&person).map(|()| chats) });
        // One of these at a time: pressing it again does nothing meanwhile.
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let accepted = accepting.await;
            let _ = this.update_in(cx, |this, window, cx| match accepted {
                Ok(_) => this.open(window, cx),
                Err(trouble) => {
                    this.opening = None;
                    this.failed(Problem::chat(&trouble, cx.language()), window, cx);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let (colours, name) = (cx.colours(), self.name(cx));
        let small = |words: SharedString| {
            div()
                .flex_none()
                .ml(px(10.))
                .text_size(px(12.))
                .font_weight(FontWeight::NORMAL)
                .text_color(colour(colours.fg_muted))
                .child(text(words))
        };
        let header = div()
            .id("header")
            .named("chat-header")
            .role(Role::Heading)
            .aria_level(4)
            .aria_label(name.clone())
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .pl(px(16.))
            .pr(px(12.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .text_size(px(TEXT_LG))
            .line_height(relative(1.2))
            .font_weight(FontWeight::SEMIBOLD);
        let Some(person) = self.person else {
            let sign = icon(icon::NOTE_STICKY).size(px(TEXT_LG));
            // The icon's box is wider than high.
            let sign = div()
                .flex_none()
                .w(px(TEXT_LG * 1.25))
                .mr(px(8.))
                .flex()
                .justify_center()
                .child(sign.text_color(colour(colours.fg_muted)));
            return header.child(sign).child(text(name)).child(small(cx.t("chat.notes.onlyYou")));
        };
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let directory = home.directory();
        let Some(profile) = directory.profile(person) else { return header.child(text(name)) };
        let (status, last_online) = (directory.status(person), directory.last_online(person));
        let is_blocked = directory.is_blocked(person);
        let face = home.picture(person, px(PICTURE), &store);
        let face = avatar(person, profile.username.clone(), face, px(PICTURE));
        drop(directory);
        let how = Signed {
            side: PICTURE,
            mark: Mark::Tiny,
            sign: sign_of(status, colours),
            opacity: 1.,
            behind: Behind { shade: colour(colours.bg_subtle), under: None },
        };
        let words = {
            let home = self.home.clone();
            move |cx: &mut App| {
                let directory = home.read(cx).directory();
                let (status, last) = (directory.status(person), directory.last_online(person));
                drop(directory);
                status_words(status, last, cx)
            }
        };
        let face = div().flex_none().mr(px(8.)).child(with_sign(face, how, words, cx));
        let seen = (status == Status::Offline).then(|| {
            let seen = small(status_words(status, last_online, cx));
            seen.max_w(relative(0.5)).truncate().named("last-seen")
        });
        let title = div()
            .min_w_0()
            .mr(px(8.))
            .flex()
            .items_baseline()
            .child(div().min_w_0().truncate().child(text(name)))
            .children(seen);
        let unblock = is_blocked.then(|| {
            let unblock = Button::new("unblock", cx.t("chat.blocked.unblock"));
            let unblock = unblock.kind(Kind::Secondary).size(Size::Small).called("unblock");
            let press = cx.listener(move |_, _, _, cx| set_blocked(person, false, cx).detach());
            let place = div().flex_none().ml_auto().line_height(relative(1.5));
            place.child(unblock.on_press(press))
        });
        header.child(face).child(title).children(unblock)
    }

    /// In the place of a chat that can't be trusted.
    fn warning(&self, trust: Trust, cx: &mut Context<Self>) -> AnyElement {
        let (colours, name) = (cx.colours(), self.name(cx));
        let name: &[(&str, &dyn std::fmt::Display)] = &[("name", &name)];
        let is_changed = trust == Trust::Changed;
        let (title, body) = match is_changed {
            true => ("chat.contactKey.changedTitle", "chat.contactKey.changedBody"),
            false => ("chat.contactKey.invalidTitle", "chat.contactKey.invalidBody"),
        };
        let (title, body) = (cx.t_with(title, name), cx.t_with(body, name));
        let accept = is_changed.then(|| {
            let accept = Button::new("accept", cx.t("chat.contactKey.accept"));
            let accept = accept.kind(Kind::Warning).size(Size::Small).called("accept");
            let accept = accept.disabled(self.opening.is_some());
            let press = cx.listener(|this, _, window, cx| this.accept(window, cx));
            div().flex().child(accept.on_press(press))
        });
        let warning = div()
            .id("key-warning")
            .role(Role::Alert)
            .aria_label(title.clone())
            .aria_description(body.clone())
            .p(px(16.))
            .border_1()
            .border_color(colour(colours.danger))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .child(div().font_weight(FontWeight::BOLD).child(text(title)))
            .child(div().my(px(8.)).text_color(colour(colours.fg_muted)).child(text(body)))
            .children(accept);
        div().m(px(16.)).child(warning.named("key-warning")).into_any_element()
    }
}

impl Focusable for Direct {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.now {
            Now::Open(pane) => pane.focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

impl Render for Direct {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inside = match &self.now {
            Now::Nothing => div().into_any_element(),
            Now::Open(pane) => pane.clone().into_any_element(),
            Now::Refused(trust) => self.warning(*trust, cx),
            Now::Failed(failed) => failed.clone().into_any_element(),
        };
        let is_open = matches!(self.now, Now::Open(_));
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(!is_open, |it| it.track_focus(&self.focus))
            .bg(colour(cx.colours().bg_subtle))
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(self.header(cx))
            .child(self.no_code.clone())
            .child(div().flex_1().min_h_0().child(inside))
    }
}
