//! What somebody sees instead of the app: terms they haven't accepted, waiting to be let in, a keyring that's locked
//! (`TermsGate.jsx`, `PendingApproval.jsx`).

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, Render, ScrollHandle, SharedString, Task, Window,
    div, prelude::*, px,
};
use voicaw_client::account::{self, Trouble};
use voicaw_client::editor::Field;
use voicaw_client::server::Server;
use zeroize::Zeroizing;

use crate::button::{Button, Kind};
use crate::form::{self, Check};
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::session::{Sessions, State};
use crate::ui::{colour, text};

use super::{card, hint, other_way, wrong};

/// For someone who hasn't accepted the current terms of use: from before there were any, or since they changed.
pub struct Terms {
    sessions: Entity<Sessions>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    has_agreed: bool,
    saving: Option<Task<()>>,
    has_failed: bool,
}

impl Terms {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        // Which terms they are may only be known in a moment.
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        Self {
            sessions,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            has_agreed: false,
            saving: None,
            has_failed: false,
        }
    }

    fn accept(&mut self, cx: &mut Context<Self>) {
        let sessions = self.sessions.read(cx);
        let server = sessions.server().cloned().zip(sessions.config().terms_version.clone());
        let Some((server, version)) = server else { return };
        self.has_failed = false;
        self.saving = Some(cx.spawn(async move |this, cx| {
            let saved = account::accept_terms(&server, &version).await.is_ok();
            let _ = this.update(cx, |this, cx| {
                this.saving = None;
                this.has_failed = !saved;
                if saved {
                    this.sessions.update(cx, |sessions, cx| {
                        sessions.change_account(|account| account.has_accepted_terms = true, cx);
                    });
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Focusable for Terms {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// As a link in a text, to a page on the web.
fn web_link(name: &'static str, words: SharedString, address: String) -> Button {
    Button::new(name, words)
        .kind(Kind::UnderlinedLink)
        .size(crate::button::Size::Bare)
        .called(name)
        .on_press(move |_, _, cx| form::open_link(&address, cx))
}

fn log_out(sessions: &Entity<Sessions>, cx: &mut App) {
    sessions.update(cx, Sessions::log_out);
}

impl Render for Terms {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let config = self.sessions.read(cx).config();
        let has_version = config.terms_version.is_some();
        let (terms, privacy) = (config.terms_url.clone(), config.privacy_url.clone());
        let is_saving = self.saving.is_some();
        let this = cx.weak_entity();
        let agree = Check::new("agree", self.has_agreed)
            .words(&cx.t("auth.terms.agree"))
            .text_size(14.)
            .disabled(is_saving)
            .on_change(move |is_on, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.has_agreed = is_on;
                    cx.notify();
                });
            });
        let go_on = Button::new("go-on", cx.t("auth.terms.continue"))
            .wide()
            .called("go-on")
            .disabled(!self.has_agreed || is_saving || !has_version)
            .on_press(cx.listener(|this, _, _, cx| this.accept(cx)));
        let sessions = self.sessions.clone();
        let leave = other_way("log-out", cx.t("auth.terms.logOut"))
            .on_press(move |_, _, cx| log_out(&sessions, cx));
        let links = div()
            .mb(px(16.))
            .flex()
            .flex_wrap()
            .gap_x(px(16.))
            .gap_y(px(4.))
            .child(web_link("terms", cx.t("auth.terms.read"), terms))
            .child(web_link("privacy", cx.t("auth.terms.privacy"), privacy));
        let inside = div()
            .track_focus(&self.focus)
            .child(div().mb(px(16.)).child(text(cx.t("auth.terms.text"))))
            .child(links)
            .child(div().mb(px(12.)).child(agree).named("agree"))
            .children(self.has_failed.then(|| wrong(cx.t("auth.terms.error"), cx)))
            .child(div().mt(px(8.)).child(go_on))
            .child(div().mt(px(8.)).flex().child(leave));
        card("terms-gate", cx.t("auth.terms.title"), &self.scroll, inside, window, cx)
    }
}

/// Until an admin lets them in, which opens the app by itself.
pub struct Pending {
    sessions: Entity<Sessions>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    password: Entity<MessageBox>,
    /// They'd rather not wait: that deletes their account.
    is_leaving: bool,
    deleting: Option<Task<()>>,
    trouble: Option<Trouble>,
}

impl Pending {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let password = form::field(Field::Secret, cx.t("auth.password"), None, window, cx);
        cx.subscribe(&password, |this, _, event, cx| match event {
            BoxEvent::Submitted => this.withdraw(cx),
            // Its button waits for a password.
            BoxEvent::Changed { edited: true } => cx.notify(),
            _ => {}
        })
        .detach();
        Self {
            sessions: Sessions::of(cx),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            password,
            is_leaving: false,
            deleting: None,
            trouble: None,
        }
    }

    fn who(&self, cx: &App) -> Option<(Server, String)> {
        let sessions = self.sessions.read(cx);
        let State::LoggedIn(account) = sessions.state() else { return None };
        Some((sessions.server()?.clone(), account.username.clone()))
    }

    fn withdraw(&mut self, cx: &mut Context<Self>) {
        let password = Zeroizing::new(self.password.read(cx).editor().text().to_owned());
        let Some((server, username)) = self.who(cx) else { return };
        if password.is_empty() || self.deleting.is_some() {
            return;
        }
        self.trouble = None;
        self.deleting = Some(cx.spawn(async move |this, cx| {
            let done =
                account::delete(&server, &username, &password, &Default::default(), false).await;
            let _ = this.update(cx, |this, cx| {
                this.deleting = None;
                match done {
                    Ok(()) => log_out(&this.sessions, cx),
                    Err(trouble) => this.trouble = Some(trouble),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn leaving(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_busy = self.deleting.is_some();
        let is_empty = self.password.read(cx).editor().text().is_empty();
        let label =
            if is_busy { cx.t("auth.pleaseWait") } else { cx.t("auth.pending.withdrawSubmit") };
        let delete = Button::new("withdraw-now", label)
            .kind(Kind::Danger)
            .wide()
            .called("withdraw-now")
            .disabled(is_busy || is_empty)
            .on_press(cx.listener(|this, _, _, cx| this.withdraw(cx)));
        let cancel = other_way("cancel", cx.t("common.cancel")).on_press(cx.listener(
            |this, _, window, cx| {
                this.is_leaving = false;
                this.trouble = None;
                this.password.update(cx, MessageBox::clear);
                window.focus(&this.focus, cx);
                cx.notify();
            },
        ));
        let trouble = self.trouble.as_ref().map(|it| it.text(cx.language()));
        div()
            .child(hint(cx.t("auth.pending.withdrawHint"), cx))
            .child(form::framed(&self.password, window, cx).mb(px(8.)).named("password"))
            .children(trouble.map(|trouble| wrong(trouble.into(), cx)))
            .child(div().mb(px(8.)).child(delete))
            .child(div().flex().child(cancel))
    }
}

impl Focusable for Pending {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Pending {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let username = self.who(cx).map(|(_, username)| username).unwrap_or_default();
        let sessions = self.sessions.clone();
        let leave = Button::new("log-out", cx.t("auth.pending.logOut"))
            .wide()
            .called("log-out")
            .on_press(move |_, _, cx| log_out(&sessions, cx));
        let below = if self.is_leaving {
            self.leaving(window, cx).into_any_element()
        } else {
            let withdraw = other_way("withdraw", cx.t("auth.pending.withdraw")).on_press(
                cx.listener(|this, _, window, cx| {
                    this.is_leaving = true;
                    window.focus(&this.password.focus_handle(cx), cx);
                    cx.notify();
                }),
            );
            div().flex().child(withdraw).into_any_element()
        };
        let body = cx.t_with("auth.pending.body", &[("username", &username)]);
        let inside = div()
            .track_focus(&self.focus)
            .child(div().mb(px(16.)).child(text(body)))
            .child(hint(cx.t("auth.pending.opensByItself"), cx))
            .child(div().mb(px(16.)).child(leave))
            .child(below);
        card("pending", cx.t("auth.pending.title"), &self.scroll, inside, window, cx)
    }
}

/// The system won't give the key to what's kept here. Only on Linux.
pub struct Locked {
    sessions: Entity<Sessions>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl Locked {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        Self { sessions, focus: cx.focus_handle(), scroll: ScrollHandle::new() }
    }
}

impl Focusable for Locked {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Locked {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_trying = matches!(self.sessions.read(cx).state(), State::Locked { is_trying: true });
        let does = |what: fn(&mut Sessions, &mut Context<Sessions>)| {
            let sessions = self.sessions.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| sessions.update(cx, what)
        };
        let label = if is_trying { cx.t("auth.pleaseWait") } else { cx.t("errors.tryAgain") };
        let again = Button::new("try-again", label)
            .wide()
            .called("try-again")
            .disabled(is_trying)
            .on_press(does(Sessions::try_again));
        let afresh = Button::new("afresh", cx.t("native.locked.logIn"))
            .kind(Kind::Secondary)
            .wide()
            .called("afresh")
            .disabled(is_trying)
            .on_press(does(Sessions::start_again));
        let line = div().my(px(24.)).h(px(1.)).bg(colour(cx.colours().border_light));
        let inside = div()
            .track_focus(&self.focus)
            .child(div().mb(px(16.)).child(text(cx.t("native.locked.text"))))
            .child(again)
            .child(line)
            .child(hint(cx.t("native.locked.afresh"), cx))
            .child(afresh);
        card("locked", cx.t("native.locked.title"), &self.scroll, inside, window, cx)
    }
}
