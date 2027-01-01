//! Who's logged in, for everything on screen to know (`AuthProvider.jsx`, `App.jsx`, `services/logout.js`).
//!
//! Whoever was logged in is again at once, as they were kept; how their account is now is asked meanwhile.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{join_all, select};
use futures::{StreamExt, pin_mut};
use gpui::{App, AppContext, AsyncApp, Context, Entity, Global, Task, WeakEntity};
use voicaw_client::account::{self, Account, Session, Trouble};
use voicaw_client::device::{self, Kept, Keyring};
use voicaw_client::member::Member;
use voicaw_client::server::{Config, Ended, Live, News, Place, Server};
use voicaw_desktop::idle::idle;

use crate::connection::Connection;
use crate::home::Home;
use crate::look::Looks;
use crate::pages::Pages;
use crate::toast::Toasts;

/// Between asking how the account is, while there's no answer.
const ASKS_AGAIN: Duration = Duration::from_secs(3);
/// While somebody waits to be let in, in case the connection missed that they were.
const PENDING_AGAIN: Duration = Duration::from_secs(60);
/// The same for the server's config, twice as long each time up to the second.
const CONFIG_AGAIN: (Duration, Duration) = (Duration::from_secs(2), Duration::from_secs(30));
/// How long the computer hasn't been used: about as often as the server's told of it.
const ASKS_COMPUTER: Duration = Duration::from_secs(15);
/// How long the server has to end a login that's over here already.
const LOGOUT: Duration = Duration::from_secs(5);

pub enum State {
    /// Nothing to show yet: it's only for a moment.
    Starting,
    /// The system won't give the key to what's kept. `is_trying`: it's asked again just now.
    Locked {
        is_trying: bool,
    },
    LoggedOut,
    LoggedIn(Account),
    /// The system has no way to talk to any server: it has no certificates.
    NoCertificates,
}

/// There's one. To be observed.
pub struct Sessions {
    folder: Option<PathBuf>,
    state: State,
    writes: Option<UnboundedSender<Write>>,
    server: Option<Server>,
    config: Rc<Config>,
    /// Why somebody isn't logged in any more, for the login page to say once.
    ended: Option<Trouble>,
    /// What goes on for as long as it's this server, and this login.
    of_server: Vec<Task<()>>,
    of_login: Vec<Task<()>>,
}

/// What's to be kept from now on. One after the other, or a renewed login could come before the login itself.
type Write = Box<dyn FnOnce(&Member) -> Result<(), device::Trouble> + Send>;

struct Shared(Entity<Sessions>);
impl Global for Shared {}

type Opened = Result<(Member, Option<Kept>), device::Trouble>;

impl Sessions {
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(Shared(sessions)) = cx.try_global() {
            return sessions.clone();
        }
        let sessions = cx.new(|_| Self {
            folder: None,
            state: State::Starting,
            writes: None,
            server: None,
            config: Rc::default(),
            ended: None,
            of_server: Vec::new(),
            of_login: Vec::new(),
        });
        cx.set_global(Shared(sessions.clone()));
        sessions
    }

    /// The app's starting. `folder`: where it keeps what's its own.
    pub fn start(folder: Option<PathBuf>, cx: &mut App) {
        Self::of(cx).update(cx, |this, cx| {
            this.folder = folder;
            this.open(Member::open, cx);
        });
    }

    /// The person may have opened their keyring now.
    pub fn try_again(&mut self, cx: &mut Context<Self>) {
        self.open(Member::open, cx);
    }

    /// Without what's kept, which is forgotten.
    pub fn start_again(&mut self, cx: &mut Context<Self>) {
        self.open(Member::start_again, cx);
    }

    fn open(
        &mut self,
        how: fn(Option<&std::path::Path>, &Keyring) -> Result<Member, device::Trouble>,
        cx: &mut Context<Self>,
    ) {
        if let State::Locked { is_trying } = &mut self.state {
            *is_trying = true;
            cx.notify();
        }
        let folder = self.folder.clone();
        let opening = cx.background_spawn(async move {
            #[cfg(target_os = "linux")]
            let keyring = Keyring::Desktop;
            #[cfg(windows)]
            let keyring = Keyring;
            let member = how(folder.as_deref(), &keyring)?;
            let who = member.who();
            Ok((member, who))
        });
        cx.spawn(async move |this, cx| {
            let opened: Opened = opening.await;
            // Fails when the app's just quitting.
            let _ = this.update(cx, |this, cx| this.opened(opened, cx));
        })
        .detach();
    }

    fn opened(&mut self, opened: Opened, cx: &mut Context<Self>) {
        let Ok((member, who)) = opened else {
            self.state = State::Locked { is_trying: false };
            return cx.notify();
        };
        let (writes, mut given) = unbounded::<Write>();
        self.writes = Some(writes);
        cx.background_spawn(async move {
            while let Some(write) = given.next().await {
                // Without room on the disk it's as it is until the app's closed.
                let _ = write(&member);
            }
        })
        .detach();
        match who {
            Some(Kept { place, session }) => self.go_to(place, Some(session), cx),
            None => self.go_to(cx.settings().server(), None, cx),
        }
    }

    fn write(&self, write: impl FnOnce(&Member) -> Result<(), device::Trouble> + Send + 'static) {
        if let Some(writes) = &self.writes {
            // Its reader is there for as long as this is.
            let _ = writes.unbounded_send(Box::new(write));
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn server(&self) -> Option<&Server> {
        self.server.as_ref()
    }

    /// As far as the server's said.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The same, to be held on to.
    pub fn shared_config(&self) -> Rc<Config> {
        self.config.clone()
    }

    pub fn take_ended(&mut self) -> Option<Trouble> {
        self.ended.take()
    }

    /// Everything's about this server from now on.
    fn go_to(&mut self, place: Place, session: Option<Session>, cx: &mut Context<Self>) {
        let login = session.as_ref().map(|session| session.login.clone());
        let making = cx.background_spawn(async move { Server::new(place, login) });
        self.of_server = vec![cx.spawn(async move |this, cx| {
            let server = making.await;
            let _ = this.update(cx, |this, cx| {
                let Some(server) = server else {
                    this.state = State::NoCertificates;
                    return cx.notify();
                };
                Connection::of(cx).update(cx, |connection, cx| connection.follow(&server, cx));
                this.server = Some(server.clone());
                this.config = Rc::default();
                this.of_server
                    .push(cx.spawn(async move |this, cx| ask_config(&server, this, cx).await));
                match session {
                    Some(session) => this.entered(session.account, cx),
                    None => {
                        this.state = State::LoggedOut;
                        cx.notify();
                    }
                }
            });
        })];
    }

    /// Another server's chosen on the login page.
    pub fn choose(&mut self, place: Place, cx: &mut Context<Self>) {
        cx.change_settings(|settings| settings.set_server(&place));
        self.go_to(place, None, cx);
    }

    /// Somebody's logged in, on the login page, which may still have something to show them. Gives who.
    pub fn keep(&mut self, session: Session) -> Account {
        let account = session.account.clone();
        if let Some(server) = &self.server {
            server.set_login(Some(session.login.clone()));
            let place = server.place().clone();
            self.write(move |member| member.enter(place, session));
        }
        account
    }

    /// And on into the app.
    pub fn enter(&mut self, account: Account, cx: &mut Context<Self>) {
        // What was found out about them since they were kept.
        if let Some(login) = self.server.as_ref().and_then(Server::login) {
            let account = account.clone();
            self.write(move |member| member.update(&login.session, account));
        }
        self.entered(account, cx);
    }

    fn entered(&mut self, account: Account, cx: &mut Context<Self>) {
        let Some(server) = self.server.clone() else { return };
        self.ended = None;
        self.state = State::LoggedIn(account);
        let connection = Connection::of(cx);
        let (live, mut news) = Live::start(&server, connection.read(cx).presence().clone());
        let live = Rc::new(live);
        let of_computer = Rc::downgrade(&live);
        connection.update(cx, |connection, _| connection.set_live(Some(live)));
        self.open_pages(cx);
        let mut logins = server.logins();
        let asks = server.clone();
        self.of_login = vec![
            cx.spawn(async move |_, cx| {
                while let Some(live) = of_computer.upgrade() {
                    let asked = cx.background_spawn(idle(&voicaw_desktop::Place::Desktop)).await;
                    live.set_computer(asked.map(|it| (it.since, it.is_locked)));
                    drop(live);
                    cx.background_executor().timer(ASKS_COMPUTER).await;
                }
            }),
            cx.spawn(async move |this, cx| {
                while let Some(news) = news.recv().await {
                    if this.update(cx, |this, cx| this.heard(news, cx)).is_err() {
                        return;
                    }
                }
            }),
            cx.spawn(async move |this, cx| {
                while logins.changed().await.is_ok() {
                    let login = logins.borrow_and_update().clone();
                    let Some(login) = login else { return };
                    let write = |this: &mut Self, _: &mut Context<Self>| {
                        this.write(move |member| member.renew(login));
                    };
                    if this.update(cx, write).is_err() {
                        return;
                    }
                }
            }),
            cx.spawn(async move |this, cx| ask_profile(&asks, this, cx).await),
        ];
        cx.notify();
    }

    /// Once nothing comes before the app any more.
    fn open_pages(&self, cx: &mut Context<Self>) {
        let State::LoggedIn(account) = &self.state else { return };
        let is_in = account.has_accepted_terms && !account.is_pending;
        if is_in && let Some(server) = self.server.as_ref().filter(|_| Home::of(cx).is_none()) {
            let write = |open: Box<dyn FnOnce(&Member) + Send>| {
                self.write(move |member| {
                    open(member);
                    Ok(())
                });
            };
            Home::start(account, server, write, cx);
        }
    }

    fn heard(&mut self, news: News, cx: &mut Context<Self>) {
        let news = Rc::new(news);
        if let Some(home) = Home::of(cx) {
            home.update(cx, |home, cx| home.hear(&news, cx));
        }
        match &*news {
            News::LoggedOut(ended) => self.left(
                match ended {
                    Ended::Suspended { reason } => {
                        Some(Trouble::Suspended { reason: reason.clone() })
                    }
                    Ended::LoggedOut | Ended::Deleted => None,
                },
                cx,
            ),
            News::Event { kind, .. } if kind == "account_approved" => {
                self.change_account(|account| account.is_pending = false, cx);
            }
            News::Event { .. } => {}
        }
    }

    /// Something about the account is known to be different, and is kept so.
    pub fn change_account(&mut self, change: impl FnOnce(&mut Account), cx: &mut Context<Self>) {
        let State::LoggedIn(now) = &mut self.state else { return };
        let before = now.clone();
        change(now);
        if *now == before {
            return;
        }
        let login = self.server.as_ref().and_then(Server::login);
        if let (Some(login), account) = (login, now.clone()) {
            self.write(move |member| member.update(&login.session, account));
        }
        self.open_pages(cx);
        cx.notify();
    }

    /// At once here. The server's told too, if it can be.
    pub fn log_out(&mut self, cx: &mut Context<Self>) {
        if let Some((server, login)) =
            self.server.clone().and_then(|server| Some((server.clone(), server.login()?)))
        {
            let timer = cx.background_executor().timer(LOGOUT);
            // Before the login's over, or the others would wait for us.
            let calling = Home::of(cx).and_then(|home| home.read(cx).calling().cloned());
            let left = calling.map(|calling| calling.read(cx).leave()).unwrap_or_default();
            let telling = async move {
                let told = async {
                    drop(join_all(left).await);
                    account::log_out(&server, login).await
                };
                pin_mut!(told, timer);
                select(told, timer).await;
            };
            cx.background_spawn(telling).detach();
        }
        self.left(None, cx);
    }

    /// The login's over.
    fn left(&mut self, why: Option<Trouble>, cx: &mut Context<Self>) {
        let State::LoggedIn(_) = self.state else { return };
        self.of_login.clear();
        Connection::of(cx).update(cx, |connection, _| connection.set_live(None));
        if let Some(server) = &self.server {
            let write = |forget: Box<dyn FnOnce(&Member) + Send>| {
                self.write(move |member| {
                    forget(member);
                    Ok(())
                });
            };
            Home::end(server, write, cx);
            if let Some(login) = server.login() {
                self.write(move |member| member.leave(&login.session));
            }
            server.set_login(None);
        }
        self.ended = why;
        self.state = State::LoggedOut;
        if cx.settings().no_code_dismissed.is_some() {
            cx.change_settings(|settings| settings.no_code_dismissed = None);
        }
        Toasts::of(cx).update(cx, |toasts, cx| toasts.clear(cx));
        Pages::of(cx).update(cx, |pages, cx| pages.clear(cx));
        cx.notify();
    }
}

/// Until it's come: pictures and more can't be shown without it.
async fn ask_config(server: &Server, this: WeakEntity<Sessions>, cx: &mut AsyncApp) {
    let (mut wait, longest) = CONFIG_AGAIN;
    loop {
        if let Ok(config) = server.get("config").send::<Config>().await {
            let _ = this.update(cx, |this, cx| {
                this.config = Rc::new(config);
                cx.notify();
            });
            return;
        }
        cx.background_executor().timer(wait).await;
        wait = (wait * 2).min(longest);
    }
}

async fn ask_profile(server: &Server, this: WeakEntity<Sessions>, cx: &mut AsyncApp) {
    loop {
        match account::profile(server).await {
            Ok(account) => {
                let is_pending = account.is_pending;
                let _ = this.update(cx, |this, cx| this.change_account(|now| *now = account, cx));
                if !is_pending {
                    return;
                }
                cx.background_executor().timer(PENDING_AGAIN).await;
            }
            Err(failure) if failure.is_login_refused() => {
                let _ = this.update(cx, |this, cx| this.left(None, cx));
                return;
            }
            // It stays as it's kept until there's an answer.
            Err(_) => cx.background_executor().timer(ASKS_AGAIN).await,
        }
    }
}
