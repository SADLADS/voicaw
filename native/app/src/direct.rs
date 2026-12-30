//! The chat with somebody, or one's own notes: who it's with, and what was said (`Dm.jsx`, `Notes.jsx`,
//! `ContactKeyWarning.jsx`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight, MouseButton,
    Render, Role, SharedString, Stateful, Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::chat::{Chat, Person, Trouble, Trust};
use voicaw_client::directory::Status;
use voicaw_client::pages::Route;
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::{HEADER_HEIGHT, TEXT_LG};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::calling::panel::Panel;
use crate::failed::Failed;
use crate::header_button::{Is, header_button};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::notices::NoRecoveryCode;
use crate::presence::{Behind, Mark, Signed, sign_of, status_words, with_sign};
use crate::safety::set_blocked;
use crate::safety_number::show_safety_number;
use crate::session::Sessions;
use crate::talk::{Talk, key_warning};
use crate::ui::{TEXT, colour, icon, text, tip};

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
    /// They've compared their safety number.
    is_verified: bool,
    /// How everybody looked when it was last drawn (`Directory::faces`).
    faces: u64,
    no_code: Entity<NoRecoveryCode>,
    /// The call with them.
    call: Option<Entity<Panel>>,
    /// While there's no chat.
    focus: FocusHandle,
}

enum Now {
    /// For a moment.
    Nothing,
    Open(Talk),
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
            if let Now::Open(talk) = &this.now {
                talk.hear(news, cx);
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
            is_verified: false,
            faces: 0,
            no_code: cx.new(NoRecoveryCode::new),
            call: None,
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
        if self.call.is_none()
            && let (Some(person), Some(calling)) =
                (self.person, self.home.read(cx).calling().cloned())
        {
            cx.observe(&calling, |_, _, cx| cx.notify()).detach();
            let home = self.home.clone();
            self.call = Some(cx.new(|cx| Panel::new(home, calling, person, window, cx)));
        }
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
        let has_other_files = matches!(&self.now, Now::Open(talk) if talk.set_config(&config));
        if std::mem::replace(&mut self.faces, faces) != faces || has_other_files {
            self.faces_changed(cx);
        }
    }

    fn faces_changed(&self, cx: &mut Context<Self>) {
        if let Now::Open(talk) = &self.now {
            talk.faces_changed(self.name(cx), self.closed(cx), cx);
        }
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
        self.is_verified = chat.trust() == Some(Trust::Verified);
        let of = self.person.map_or(Route::Notes, Route::Direct);
        let empty = if self.person.is_some() { "chat.pane.empty" } else { "chat.notes.empty" };
        let talk = Talk::new(&self.home, of, chat, self.name(cx), empty, window, cx);
        let Some(talk) = talk else { return };
        self.now = Now::Open(talk);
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

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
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
        let pins = match &self.now {
            Now::Open(talk) => {
                let tools = div().flex_none().ml_auto().flex().items_center().gap(px(6.));
                Some(
                    tools
                        .children(self.call_button(window, cx))
                        .child(talk.pins().clone())
                        .child(talk.finder().clone()),
                )
            }
            _ => None,
        };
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
            let only = small(cx.t("chat.notes.onlyYou"));
            return header.child(sign).child(text(name)).child(only).children(pins);
        };
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let directory = home.directory();
        let Some(profile) = directory.profile(person) else {
            return header.child(text(name));
        };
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
        let badge = self.badge(person, window, cx);
        header.child(face).child(title).children(badge).children(unblock).children(pins)
    }

    /// Calls them, unless there's a call already.
    fn call_button(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<gpui::Div>> {
        let person = self.with.as_ref()?.person.clone()?;
        let has_calls = self.sessions.read(cx).config().has_calls;
        if !has_calls || self.closed(cx).is_some() {
            return None;
        }
        let calls = self.home.read(cx).calling()?.read(cx).calls().clone();
        let is_busy = calls.now().is_some();
        let name = self.name(cx);
        let label = cx.t_with("chat.dm.call", &[("name", &name)]);
        let says = match is_busy {
            true => cx.t("chat.dm.alreadyInCall"),
            false => cx.t_with("chat.dm.startCall", &[("name", &name)]),
        };
        let is = if is_busy { Is::Disabled } else { Is::Off };
        let under = colour(cx.colours().online);
        let press = move |_: &ClickEvent, _: &mut Window, _: &mut App| calls.start(person.clone());
        Some(header_button(("call", icon::PHONE), (label, says), is, under, press, window, cx))
    }

    /// Whether the keys were compared, which leads to what's compared. Only for those who want to see it.
    fn badge(
        &self,
        person: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_wanted = cx.settings().privacy.safety_numbers;
        if !is_wanted || !matches!(self.now, Now::Open(_)) {
            return None;
        }
        let (colours, is_verified) = (cx.colours(), self.is_verified);
        let (words, front, line) = match is_verified {
            true => ("chat.safetyNumber.verified", colours.online, colours.online),
            false => ("chat.safetyNumber.notVerified", colours.fg_muted, colours.border_light),
        };
        let focus = own_focus("safety-badge".into(), window, cx).tab_stop(true);
        let show = cx.listener(move |this, _, window, cx| this.show_number(person, window, cx));
        let badge = div()
            .id("safety-badge")
            .named_as(move || if is_verified { "verified" } else { "not-verified" }.into())
            .role(Role::Button)
            .aria_label(cx.t(words))
            .tooltip(tip(cx.t("chat.safetyNumber.compare")))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .ml(px(10.))
            .px(px(8.))
            .py(px(1.))
            .border_1()
            .border_color(colour(line))
            .rounded(px(10.))
            .text_size(px(12.))
            .font_weight(FontWeight::NORMAL)
            .text_color(colour(front))
            .cursor_pointer()
            // The keyboard stays where it is.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(show)
            .child(text(cx.t(words)))
            .children(ring(&focus, 10., 1., window, cx));
        Some(badge.into_any_element())
    }

    fn show_number(&self, person: i64, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self.home.read(cx).directory();
        let Some(name) = directory.profile(person).map(|it| it.username.clone()) else { return };
        drop(directory);
        let this = cx.weak_entity();
        let changed = move |is_verified, _: &mut Window, cx: &mut App| {
            // It may be another page meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.is_verified = is_verified;
                cx.notify();
            });
        };
        show_safety_number(person, name.into(), self.is_verified, changed, window, cx);
    }

    /// In the place of a chat that can't be trusted.
    fn warning(&self, trust: Trust, cx: &mut Context<Self>) -> AnyElement {
        let name = self.name(cx);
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
            div().flex().child(accept.on_press(press)).into_any_element()
        });
        key_warning(Some(title), body, accept, cx).into_any_element()
    }
}

impl Focusable for Direct {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.now {
            Now::Open(talk) => talk.focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

impl Render for Direct {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inside = match &self.now {
            Now::Nothing => div().into_any_element(),
            Now::Open(talk) => talk.pane().clone().into_any_element(),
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
            .child(self.header(window, cx))
            .child(self.no_code.clone())
            .children(self.call.clone())
            .child(div().flex_1().min_h_0().child(inside))
    }
}
