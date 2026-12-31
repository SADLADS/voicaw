//! A group (`GroupDm.jsx`): what's said in it, and who's in it beside that.

mod dialogs;
mod members;
mod picture;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, ObjectFit, Render, Role,
    SharedString, Stateful, Task, Window, div, img, prelude::*, px, relative,
};
use voicaw_client::chat::{Chat, Group, Trouble};
use voicaw_client::pages::Route;
use voicaw_client::problem::Problem;
use voicaw_client::server::News;
use voicaw_client::theme::{HEADER_HEIGHT, TEXT_LG};

use crate::assets::icon;
use crate::button::{Button, Kind, Size};
use crate::calling::call_button;
use crate::calling::panel::Panel;
use crate::failed::Failed;
use crate::form_dialog::hint;
use crate::header_button::{Is, Under, header_button};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::notices::NoRecoveryCode;
use crate::session::Sessions;
use crate::talk::{Talk, key_warning};
use crate::ui::{TEXT, colour, text};

pub use dialogs::new_group;
use members::MemberList;

const PICTURE: f32 = 24.;

pub struct GroupPage {
    home: Entity<Home>,
    sessions: Entity<Sessions>,
    id: String,
    now: Now,
    opening: Option<Task<()>>,
    /// As it was last checked.
    group: Option<Arc<Group>>,
    members: Option<Entity<MemberList>>,
    /// How long a message may be.
    longest: usize,
    accepting: Option<Task<()>>,
    no_code: Entity<NoRecoveryCode>,
    call: Option<Entity<Panel>>,
    /// While there's no chat.
    focus: FocusHandle,
}

enum Now {
    /// For a moment.
    Nothing,
    Open(Talk),
    Failed(Entity<Failed>),
}

impl GroupPage {
    pub fn new(
        home: Entity<Home>,
        id: String,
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
            id,
            now: Now::Nothing,
            opening: None,
            group: None,
            members: None,
            longest: 0,
            accepting: None,
            no_code: cx.new(NoRecoveryCode::new),
            call: None,
            focus: cx.focus_handle(),
        };
        this.look(window, cx);
        this
    }

    fn name(&self, cx: &App) -> SharedString {
        let directory = self.home.read(cx).directory();
        let row = directory.group(&self.id).or(self.group.as_ref().map(|group| &group.row));
        row.map_or_else(
            || cx.t("groups.dm.group"),
            |row| directory.group_title(row, cx.language()).into(),
        )
    }

    /// Something's different: who there is, how they are, or what this device has.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.call.is_none()
            && let Some(calling) = self.home.read(cx).calling().cloned()
        {
            cx.observe(&calling, |_, _, cx| cx.notify()).detach();
            let (home, of) = (self.home.clone(), Route::Group(self.id.clone()));
            self.call = Some(cx.new(|cx| Panel::new(home, calling, of, window, cx)));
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
        if std::mem::replace(&mut self.longest, config.longest_message) != config.longest_message {
            self.open(window, cx);
        }
        if let Now::Open(talk) = &self.now {
            talk.set_config(&config);
        }
        self.changed(cx);
    }

    /// Who's in it, what it or somebody in it is called, or whether anything can be sent.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let Now::Open(talk) = &self.now else { return };
        let group = talk.group(cx);
        if let (Some(group), Some(members)) = (&group, &self.members) {
            members.update(cx, |members, cx| members.set(group.clone(), cx));
        }
        self.group = group;
        let has_problems = self.group.as_ref().is_some_and(|group| !group.problems.is_empty());
        let closed = has_problems.then(|| cx.t("groups.dm.cantSend"));
        talk.faces_changed(self.name(cx), closed, cx);
        cx.notify();
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chats) = self.home.read(cx).chats().map(|opened| opened.chats.clone()) else {
            return;
        };
        self.now = Now::Nothing;
        let id = self.id.clone();
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let chat = chats.group(&id).await;
            // Fails when it's just been left.
            let _ = this.update_in(cx, |this, window, cx| this.opened(chat, window, cx));
        }));
        cx.notify();
    }

    fn opened(&mut self, chat: Result<Chat, Trouble>, window: &mut Window, cx: &mut Context<Self>) {
        self.opening = None;
        cx.notify();
        let chat = match chat {
            Ok(chat) => chat,
            Err(trouble) => {
                return self.failed(Problem::chat(&trouble, cx.language()), window, cx);
            }
        };
        self.group = chat.as_group();
        let of = Route::Group(self.id.clone());
        let name = self.name(cx);
        let talk = Talk::new(&self.home, of, chat, name, "groups.dm.empty", window, cx);
        let Some(talk) = talk else { return };
        // It hears first who's come and gone.
        let mut before = self.group.clone();
        let messages = talk.pane().read(cx).messages().clone();
        cx.observe(&messages, move |this, messages, cx| {
            let now = messages.read(cx).chat().as_group();
            let is_same = match (&before, &now) {
                (Some(before), Some(now)) => Arc::ptr_eq(before, now),
                (before, now) => before.is_none() && now.is_none(),
            };
            if !is_same {
                before = now;
                this.changed(cx);
            }
        })
        .detach();
        self.members = self.group.clone().map(|group| {
            let home = self.home.clone();
            cx.new(|cx| MemberList::new(home, group, cx))
        });
        self.now = Now::Open(talk);
        self.changed(cx);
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

    /// The keys that some of them have now are used from here on.
    fn accept(&mut self, cx: &mut Context<Self>) {
        let chats = self.home.read(cx).chats().map(|opened| opened.chats.clone());
        let (Some(group), Some(chats)) = (self.group.clone(), chats) else { return };
        let id = self.id.clone();
        self.accepting = Some(cx.spawn(async move |this, cx| {
            let accepting = {
                let chats = chats.clone();
                cx.background_spawn(async move {
                    for problem in &group.problems {
                        if let Some(person) = group.people.iter().find(|it| it.id == problem.person)
                        {
                            chats.contacts().accept(person)?;
                        }
                    }
                    Ok::<_, Trouble>(())
                })
            };
            let done = match accepting.await {
                Ok(()) => chats.open_group(&id).await.map(drop),
                Err(trouble) => Err(trouble),
            };
            let _ = this.update(cx, |this, cx| {
                this.accepting = None;
                if let Err(trouble) = done {
                    let why = Problem::chat(&trouble, cx.language());
                    crate::toast::error(cx.t("errors.titles.generic"), why, cx);
                }
                this.changed(cx);
            });
        }));
        cx.notify();
    }

    /// Nothing can be sent until somebody's keys are sorted out.
    fn warning(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let problems = &self.group.as_ref()?.problems;
        if problems.is_empty() {
            return None;
        }
        let count = problems.len() as u64;
        let names: Vec<_> = {
            let directory = self.home.read(cx).directory();
            let name = |it: &voicaw_client::chat::Problem| match directory.name(it.person) {
                "" => it.name.clone(),
                name => name.to_owned(),
            };
            problems.iter().map(name).collect()
        };
        let body = cx.t_count("groups.dm.keyChanged", count, &[("names", &names.join(", "))]);
        let more = if problems.iter().all(|problem| problem.can_accept) {
            let accept = Button::new("accept", cx.t_count("groups.dm.acceptKeys", count, &[]))
                .kind(Kind::Warning)
                .size(Size::Small)
                .called("accept")
                .disabled(self.accepting.is_some())
                .on_press(cx.listener(|this, _, _, cx| this.accept(cx)));
            div().flex().child(accept).into_any_element()
        } else {
            hint(cx.t("groups.dm.removeAndAdd"), cx)
        };
        Some(key_warning(None, body, Some(more), cx))
    }

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let (colours, name) = (cx.colours(), self.name(cx));
        let picture = self.home.read(cx).group_picture(&self.id, px(PICTURE)).map(|picture| {
            let picture = img(picture).size(px(PICTURE)).rounded_full();
            div().flex_none().mr(px(8.)).child(picture.object_fit(ObjectFit::Cover))
        });
        let members = self.members.is_some().then(|| self.members_button(window, cx));
        let (pins, finder) = match &self.now {
            Now::Open(talk) => (Some(talk.pins().clone()), Some(talk.finder().clone())),
            _ => (None, None),
        };
        div()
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
            .font_weight(FontWeight::SEMIBOLD)
            .children(picture)
            .child(div().min_w_0().truncate().child(text(name)))
            .child(div().ml_auto())
            .children(self.call_button(window, cx))
            .children(pins.map(|pins| div().flex_none().ml(px(4.)).child(pins)))
            .children(members.map(|it| it.ml(px(4.))))
            .children(finder.map(|it| div().flex_none().ml(px(6.)).child(it)))
    }

    /// Calls everybody in it, or joins the call there is.
    fn call_button(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<gpui::Div>> {
        let can = self.group.as_ref()?.problems.is_empty();
        let words = (cx.t("groups.dm.startCall"), cx.t("groups.dm.startCallHint"));
        let id = self.id.clone();
        call_button(words, can, move |calls| calls.start_in_group(&id), window, cx)
    }

    /// Shows who's in it, or not.
    fn members_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let is_shown = !cx.settings().hides_members;
        let label = cx.t(if is_shown { "groups.dm.hideMembers" } else { "groups.dm.showMembers" });
        let under = colour(cx.colours().online);
        let press = cx.listener(|_, _, _, cx| {
            cx.change_settings(|settings| settings.hides_members = !settings.hides_members);
            cx.notify();
        });
        let sign = ("show-members", icon::USERS);
        let is = if is_shown { Is::On } else { Is::Off };
        header_button(sign, (label.clone(), label), is, Under::Chat(under), press, window, cx)
    }
}

impl Focusable for GroupPage {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.now {
            Now::Open(talk) => talk.focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

impl Render for GroupPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inside: AnyElement = match &self.now {
            Now::Nothing => div().into_any_element(),
            Now::Open(talk) => talk.pane().clone().into_any_element(),
            Now::Failed(failed) => failed.clone().into_any_element(),
        };
        let is_open = matches!(self.now, Now::Open(_));
        let members = self.members.clone().filter(|_| is_open && !cx.settings().hides_members);
        let inside = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(div().flex_1().min_w_0().h_full().child(inside))
            .children(members);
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
            .children(self.warning(cx))
            .children(self.call.clone())
            .child(inside)
    }
}
