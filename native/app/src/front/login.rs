//! Logging in, signing up and a forgotten password (`Login.jsx`). Signing up follows the server's mode: an invite when it
//! needs one, or when one skips the wait for an admin; why they want to join when an admin lets them in.

mod server_choice;

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, Render, ScrollHandle, SharedString,
    Task, Window, div, prelude::*, px,
};
use voicaw_client::account::{
    self, Account, LogIn, Recovery, SHORTEST_PASSWORD, Session, SignUp, Trouble, TwoFactor,
};
use voicaw_client::editor::Field;
use voicaw_client::encryption::RecoveryCode;
use voicaw_client::server::{Config, Server, SignUps};
use zeroize::Zeroizing;

use crate::button::{Button, Kind};
use crate::form::{self, Check};
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::session::Sessions;
use crate::ui::colour;

use super::recovery_code::NewCode;
use super::{card, hint, other_way, wrong};

use server_choice::ServerChoice;

/// The longest reason to join that the server takes (`server/signups.js`).
const LONGEST_REASON: usize = 1000;

pub struct Login {
    sessions: Entity<Sessions>,
    scroll: ScrollHandle,
    step: Step,
    server: Entity<ServerChoice>,
    name: Entity<MessageBox>,
    password: Entity<MessageBox>,
    new: NewAccount,
    forgotten: Forgotten,
    /// A two-factor one.
    code: Entity<MessageBox>,
    /// Who has the keyboard from the next picture on. Nothing here has a window of its own: the page outlives it.
    goes_to: Option<FocusHandle>,
    /// The box they agree to the terms with.
    agree: FocusHandle,
    has_agreed: bool,
    busy: Option<Task<()>>,
    trouble: Option<SharedString>,
}

struct NewAccount {
    name: Entity<MessageBox>,
    password: Entity<MessageBox>,
    invite: Entity<MessageBox>,
    reason: Entity<MessageBox>,
}

struct Forgotten {
    name: Entity<MessageBox>,
    code: Entity<MessageBox>,
    password: Entity<MessageBox>,
    again: Entity<MessageBox>,
}

enum Step {
    /// Logging in, or signing up.
    First,
    Forgotten,
    TwoFactor(Unfinished),
    NewCode {
        view: Entity<NewCode>,
        focus: FocusHandle,
    },
}

/// What a two-factor code finishes.
#[derive(Clone)]
enum Unfinished {
    LogIn(Arc<TwoFactor>),
    Recovery(Arc<Recovery>),
}

impl Unfinished {
    async fn finish(&self, code: &str) -> Result<Session, Trouble> {
        match self {
            Self::LogIn(login) => login.finish(code).await,
            Self::Recovery(recovery) => recovery.finish(code).await,
        }
    }
}

#[derive(Clone, Copy)]
enum Form {
    LogIn,
    SignUp,
    Forgotten,
    TwoFactor,
}

fn typed(field: &Entity<MessageBox>, cx: &App) -> Zeroizing<String> {
    Zeroizing::new(field.read(cx).editor().text().to_owned())
}

impl Login {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        // The form follows what the server says of itself.
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        let ended = sessions.update(cx, |sessions, _| sessions.take_ended());
        let trouble = ended.map(|why| why.text(cx.language()).into());
        let username = cx.t("auth.username");
        let labels = [
            username.clone(),
            cx.t("auth.password"),
            cx.t("auth.register.usernamePlaceholder"),
            cx.t("auth.register.passwordPlaceholder"),
            cx.t("auth.register.invitePlaceholder"),
            cx.t("auth.register.reasonPlaceholder"),
            username,
            cx.t("auth.recover.codePlaceholder"),
            cx.t("auth.recover.newPasswordPlaceholder"),
            cx.t("auth.recover.confirmPlaceholder"),
            cx.t("auth.twoFactor.codePlaceholder"),
        ];
        let mut labels = labels.into_iter();
        let mut field = |form, kind, longest| {
            let label = labels.next().expect("one for each");
            Self::field(form, kind, label, longest, window, cx)
        };
        use Field::{Line, Lines, Secret};
        // In the labels' order.
        let name = field(Form::LogIn, Line, None);
        let password = field(Form::LogIn, Secret, None);
        let new = NewAccount {
            name: field(Form::SignUp, Line, Some(32)),
            password: field(Form::SignUp, Secret, None),
            invite: field(Form::SignUp, Line, None),
            reason: field(Form::SignUp, Lines, Some(LONGEST_REASON)),
        };
        let forgotten = Forgotten {
            name: field(Form::Forgotten, Line, None),
            code: field(Form::Forgotten, Line, None),
            password: field(Form::Forgotten, Secret, None),
            again: field(Form::Forgotten, Secret, None),
        };
        let code = field(Form::TwoFactor, Line, None);
        Self {
            sessions,
            scroll: ScrollHandle::new(),
            step: Step::First,
            server: cx.new(|cx| ServerChoice::new(window, cx)),
            name,
            password,
            new,
            forgotten,
            code,
            goes_to: None,
            agree: cx.focus_handle(),
            has_agreed: false,
            busy: None,
            trouble,
        }
    }

    /// Enter in it sends its form.
    fn field(
        form: Form,
        kind: Field,
        label: SharedString,
        longest: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<MessageBox> {
        let field = form::field(kind, label, longest, window, cx);
        cx.subscribe(&field, move |this, _, event, cx| {
            if matches!(event, BoxEvent::Submitted) {
                this.send(form, cx);
            }
        })
        .detach();
        field
    }

    fn turn_to(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        self.trouble = None;
        self.scroll.set_offset(gpui::Point::default());
        self.goes_to = Some(self.focus_handle(cx));
        cx.notify();
    }

    fn fail(&mut self, why: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.trouble = Some(why.into());
        self.scroll.set_offset(gpui::Point::default());
        cx.notify();
    }

    /// The first of these that has nothing in it gets the keyboard, and why it's needed is said.
    fn lacks(
        &mut self,
        needed: &[(&Entity<MessageBox>, SharedString)],
        cx: &mut Context<Self>,
    ) -> bool {
        let empty = needed.iter().find(|(field, _)| typed(field, cx).is_empty());
        let Some((field, why)) = empty else { return false };
        self.goes_to = Some(field.focus_handle(cx));
        self.fail(why.clone(), cx);
        true
    }

    /// Does `work` off the window's thread, then goes on with what came of it.
    fn wait_for<T: Send + 'static>(
        &mut self,
        work: impl Future<Output = Result<T, Trouble>> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.trouble = None;
        let work = cx.background_spawn(work);
        self.busy = Some(cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match done {
                    Ok(done) => then(this, done, cx),
                    Err(trouble) => this.refused(&trouble, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn refused(&mut self, trouble: &Trouble, cx: &mut Context<Self>) {
        let words = match trouble.code() {
            Some("two_factor_expired") if matches!(self.step, Step::TwoFactor(_)) => {
                self.turn_to(Step::First, cx);
                cx.t("auth.twoFactor.expired")
            }
            Some("invite_required") => cx.t("auth.errors.inviteRequired"),
            Some("invalid_invite") => cx.t("auth.errors.invalidInvite"),
            Some("reason_required") => cx.t("auth.errors.reasonRequired"),
            Some("reason_too_long") => {
                cx.t_count("auth.errors.reasonTooLong", LONGEST_REASON as u64, &[])
            }
            Some("username") => cx.t("auth.errors.usernameRules"),
            _ => trouble.text(cx.language()).into(),
        };
        self.fail(words, cx);
    }

    fn send(&mut self, form: Form, cx: &mut Context<Self>) {
        let Some(server) = self.sessions.read(cx).server().cloned() else { return };
        if self.busy.is_some() {
            return;
        }
        match form {
            Form::LogIn => self.log_in(server, cx),
            Form::SignUp => self.sign_up(server, cx),
            Form::Forgotten => self.recover(server, cx),
            Form::TwoFactor => self.give_code(cx),
        }
    }

    fn log_in(&mut self, server: Server, cx: &mut Context<Self>) {
        let both = cx.t("auth.errors.usernameAndPasswordRequired");
        let (name, password) = (self.name.clone(), self.password.clone());
        if self.lacks(&[(&name, both.clone()), (&password, both)], cx) {
            return;
        }
        let (name, password) = (typed(&name, cx), typed(&password, cx));
        let work = async move { account::log_in(&server, &name, &password).await };
        let then = |this: &mut Self, done, cx: &mut Context<Self>| match done {
            LogIn::Done(session) => this.logged_in(*session, cx),
            LogIn::TwoFactor(login) => {
                this.ask_code(Unfinished::LogIn(Arc::new(login)), cx);
            }
        };
        self.wait_for(work, then, cx);
    }

    fn ask_code(&mut self, of: Unfinished, cx: &mut Context<Self>) {
        self.code.update(cx, MessageBox::clear);
        self.turn_to(Step::TwoFactor(of), cx);
    }

    fn give_code(&mut self, cx: &mut Context<Self>) {
        let Step::TwoFactor(of) = &self.step else { return };
        let (code, of) = (typed(&self.code, cx), of.clone());
        if code.trim().is_empty() {
            return;
        }
        let work = async move { of.finish(&code).await };
        self.wait_for(work, Self::logged_in, cx);
    }

    fn logged_in(&mut self, session: Session, cx: &mut Context<Self>) {
        let account = self.sessions.update(cx, |sessions, _| sessions.keep(session));
        if account.has_recovery_code {
            return self.enter(account, cx);
        }
        // From before there were any: they get one now.
        let code = RecoveryCode::new();
        let (sessions, password) = (self.sessions.clone(), typed(&self.password, cx));
        let (name, new, skipped) = (account.username.clone(), code.clone(), account.clone());
        let store = move |cx: &mut App| {
            let Some(server) = sessions.read(cx).server().cloned() else {
                return Task::ready(Ok(()));
            };
            let (password, new, sessions) = (password.clone(), new.clone(), sessions.clone());
            let mut account = account.clone();
            cx.spawn(async move |cx| {
                let name = account.username.clone();
                let storing = async move {
                    account::save_recovery_code(&server, &name, &password, &new).await
                };
                cx.background_spawn(storing).await?;
                account.has_recovery_code = true;
                sessions.update(cx, |sessions, cx| sessions.enter(account, cx));
                Ok(())
            })
        };
        let sessions = self.sessions.clone();
        let intro = Some(cx.t("auth.recoveryCode.introNoCode"));
        let view = NewCode::new(code, name, intro, store).or_skip(move |cx| {
            sessions.update(cx, |sessions, cx| sessions.enter(skipped.clone(), cx));
        });
        self.show_code(view, cx);
    }

    fn show_code(&mut self, view: NewCode, cx: &mut Context<Self>) {
        let step = Step::NewCode { view: cx.new(|_| view), focus: cx.focus_handle() };
        self.turn_to(step, cx);
    }

    fn enter(&self, account: Account, cx: &mut Context<Self>) {
        self.sessions.update(cx, |sessions, cx| sessions.enter(account, cx));
    }

    fn sign_up(&mut self, server: Server, cx: &mut Context<Self>) {
        let both = cx.t("auth.errors.usernameAndPasswordRequired");
        let config = self.sessions.read(cx).config().clone();
        let NewAccount { name, password, invite, reason } = &self.new;
        let [name, password, invite, reason] = [name, password, invite, reason].map(Entity::clone);
        let has_invite = !typed(&invite, cx).trim().is_empty();
        let mut needed = vec![(&name, both.clone()), (&password, both)];
        match config.sign_ups {
            SignUps::Invite => needed.push((&invite, cx.t("auth.errors.inviteRequired"))),
            SignUps::Request if config.needs_reason && !has_invite => {
                needed.push((&reason, cx.t("auth.errors.reasonRequired")));
            }
            _ => {}
        }
        if self.lacks(&needed, cx) {
            return;
        }
        if !self.has_agreed {
            self.goes_to = Some(self.agree.clone());
            return self.fail(cx.t("native.termsNeeded"), cx);
        }
        let [name, password, invite, reason] =
            [name, password, invite, reason].map(|field| typed(&field, cx));
        if !account::is_username(&name) {
            return self.fail(cx.t("auth.errors.usernameRules"), cx);
        }
        let mode = config.sign_ups;
        let work = async move {
            let new = SignUp {
                username: &name,
                password: &password,
                invite: if mode == SignUps::Open { "" } else { &invite },
                reason: if mode == SignUps::Request { &reason } else { "" },
                terms: config.terms_version.as_deref(),
            };
            account::sign_up(&server, new).await
        };
        self.wait_for(work, Self::signed_up, cx);
    }

    fn signed_up(&mut self, (session, code): (Session, RecoveryCode), cx: &mut Context<Self>) {
        let account = self.sessions.update(cx, |sessions, _| sessions.keep(session));
        let (sessions, name) = (self.sessions.clone(), account.username.clone());
        let enter = move |cx: &mut App| {
            sessions.update(cx, |sessions, cx| sessions.enter(account.clone(), cx));
            Task::ready(Ok(()))
        };
        self.show_code(NewCode::new(code, name, None, enter), cx);
    }

    fn recover(&mut self, server: Server, cx: &mut Context<Self>) {
        let Forgotten { name, code, password, again } = &self.forgotten;
        let [name, code, password, again] = [name, code, password, again].map(Entity::clone);
        let needed = [
            (&name, cx.t("auth.errors.usernameRequired")),
            (&code, cx.t("auth.errors.notARecoveryCode")),
            (&password, cx.t("auth.errors.passwordRequired")),
            (&again, cx.t("auth.recover.passwordsDontMatch")),
        ];
        if self.lacks(&needed, cx) {
            return;
        }
        let [name, code, password, again] =
            [name, code, password, again].map(|field| typed(&field, cx));
        if password != again {
            return self.fail(cx.t("auth.recover.passwordsDontMatch"), cx);
        }
        let work = async move { account::recover(&server, &name, &code, &password).await };
        self.wait_for(work, Self::recovering, cx);
    }

    /// The old code was right. It's replaced only once they've kept the new one.
    fn recovering(&mut self, recovery: Recovery, cx: &mut Context<Self>) {
        let (code, recovery) = (recovery.new_code.clone(), Arc::new(recovery));
        let name = typed(&self.forgotten.name, cx).to_string();
        let this = cx.weak_entity();
        let finish = move |cx: &mut App| {
            let recovery = recovery.clone();
            if recovery.needs_two_factor {
                let _ = this.update(cx, |this, cx| {
                    this.ask_code(Unfinished::Recovery(recovery), cx);
                });
                return Task::ready(Ok(()));
            }
            let this = this.clone();
            cx.spawn(async move |cx| {
                let finishing = async move { recovery.finish("").await };
                let session = cx.background_spawn(finishing).await?;
                let _ = this.update(cx, |this, cx| {
                    let account = this.sessions.update(cx, |sessions, _| sessions.keep(session));
                    this.enter(account, cx);
                });
                Ok(())
            })
        };
        let intro = Some(cx.t("auth.recoveryCode.introReplaced"));
        self.show_code(NewCode::new(code, name, intro, finish), cx);
    }
}

impl Focusable for Login {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.step {
            Step::First => self.name.focus_handle(cx),
            Step::Forgotten => self.forgotten.name.focus_handle(cx),
            Step::TwoFactor(_) => self.code.focus_handle(cx),
            Step::NewCode { focus, .. } => focus.clone(),
        }
    }
}

fn framed(
    name: &'static str,
    field: &Entity<MessageBox>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    form::framed(field, window, cx).mb(px(8.)).named(name).into_any_element()
}

impl Login {
    fn send_button(
        &self,
        name: &'static str,
        label: SharedString,
        kind: Kind,
        form: Form,
        cx: &Context<Self>,
    ) -> Button {
        let is_busy = self.busy.is_some();
        Button::new(name, if is_busy { cx.t("auth.pleaseWait") } else { label })
            .kind(kind)
            .wide()
            .called(name)
            .disabled(is_busy)
            .on_press(cx.listener(move |this, _, _, cx| this.send(form, cx)))
    }

    fn back(&self, label: SharedString, cx: &Context<Self>) -> impl IntoElement + use<> {
        let back = other_way("back", label)
            .on_press(cx.listener(|this, _, _, cx| this.turn_to(Step::First, cx)));
        div().mt(px(16.)).flex().child(back)
    }

    fn first(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let log_in =
            self.send_button("log-in", cx.t("auth.login.submit"), Kind::Primary, Form::LogIn, cx);
        let forgot = other_way("forgot", cx.t("auth.login.forgotPassword"))
            .on_press(cx.listener(|this, _, _, cx| this.turn_to(Step::Forgotten, cx)));
        div()
            .child(self.server.clone())
            .children(self.trouble.clone().map(|trouble| wrong(trouble, cx)))
            .child(framed("name", &self.name, window, cx))
            .child(framed("password", &self.password, window, cx))
            .child(log_in)
            .child(div().mt(px(8.)).flex().child(forgot))
            .child(div().my(px(24.)).h(px(1.)).bg(colour(cx.colours().border_light)))
            .children(self.signing_up(window, cx))
    }

    fn signing_up(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Config { sign_ups, needs_reason, terms_url, .. } =
            self.sessions.read(cx).config().clone();
        let shortest = SHORTEST_PASSWORD as u64;
        let mut parts = vec![
            framed("new-name", &self.new.name, window, cx),
            framed("new-password", &self.new.password, window, cx),
            hint(cx.t_count("auth.register.passwordHint", shortest, &[]), cx).into_any_element(),
        ];
        if sign_ups != SignUps::Open {
            let (inside, below) = if sign_ups == SignUps::Invite {
                (cx.t("auth.register.invitePlaceholder"), cx.t("auth.register.inviteHint"))
            } else {
                (cx.t("auth.register.inviteOptionalPlaceholder"), cx.t("auth.register.requestHint"))
            };
            self.new.invite.update(cx, |field, _| field.set_placeholder(inside));
            parts.push(framed("invite", &self.new.invite, window, cx));
            parts.push(hint(below, cx).into_any_element());
        }
        if sign_ups == SignUps::Request {
            let inside = if needs_reason {
                cx.t("auth.register.reasonPlaceholder")
            } else {
                cx.t("auth.register.reasonOptionalPlaceholder")
            };
            self.new.reason.update(cx, |field, _| field.set_placeholder(inside));
            let frame = form::framed(&self.new.reason, window, cx);
            let reason = form::framed_lines(frame, &self.new.reason, 3., 72., window, cx);
            parts.push(reason.mb(px(8.)).named("reason").into_any_element());
        }
        let this = cx.weak_entity();
        let agree = Check::new("agree", self.has_agreed)
            .focus(&self.agree)
            .text_size(14.)
            .pieces(&cx.language().pieces("auth.register.agree", None, &[]), |tag| {
                (tag == "terms").then(|| terms_url.clone().into())
            })
            .on_change(move |is_on, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.has_agreed = is_on;
                    cx.notify();
                });
            });
        parts.push(div().mb(px(12.)).child(agree).named("agree").into_any_element());
        let sign_up = self.send_button(
            "sign-up",
            cx.t("auth.register.submit"),
            Kind::Secondary,
            Form::SignUp,
            cx,
        );
        parts.push(sign_up.into_any_element());
        parts
    }

    fn forgotten(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let Forgotten { name, code, password, again } = &self.forgotten;
        let label = cx.t("auth.recover.submit");
        div()
            .child(hint(cx.t("auth.recover.hint"), cx))
            .children(self.trouble.clone().map(|trouble| wrong(trouble, cx)))
            .child(framed("name", name, window, cx))
            .child(framed("recovery-code", code, window, cx))
            .child(framed("new-password", password, window, cx))
            .child(framed("again", again, window, cx))
            .child(self.send_button("recover", label, Kind::Primary, Form::Forgotten, cx))
            .child(self.back(cx.t("auth.recover.backToLogin"), cx))
    }

    fn two_factor(
        &self,
        of: &Unfinished,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let label = match of {
            Unfinished::LogIn(_) => cx.t("auth.twoFactor.submit"),
            Unfinished::Recovery(_) => cx.t("auth.recover.submit"),
        };
        div()
            .child(hint(cx.t("auth.twoFactor.hint"), cx))
            .children(self.trouble.clone().map(|trouble| wrong(trouble, cx)))
            .child(framed("two-factor-code", &self.code, window, cx))
            .child(self.send_button("give-code", label, Kind::Primary, Form::TwoFactor, cx))
            .child(self.back(cx.t("auth.twoFactor.back"), cx))
    }
}

impl Render for Login {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(focus) = self.goes_to.take() {
            window.focus(&focus, cx);
        }
        let (title, inside) = match &self.step {
            Step::First => (cx.t("auth.login.title"), self.first(window, cx)),
            Step::Forgotten => (cx.t("auth.recover.title"), self.forgotten(window, cx)),
            Step::TwoFactor(of) => (cx.t("auth.twoFactor.title"), self.two_factor(of, window, cx)),
            Step::NewCode { view, focus } => {
                let view = div().track_focus(focus).child(view.clone());
                (cx.t("auth.recoveryCode.title"), view)
            }
        };
        card("login", title, &self.scroll, inside, window, cx)
    }
}
