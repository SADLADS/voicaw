//! Talking to the server: which one, asking it things, and what can go wrong.

mod address;
mod config;
mod failure;
mod live;
mod login;
mod own_links;
pub use own_links::invite_code;
mod reach;

use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, HeaderMap};
use reqwest::{Client, ClientBuilder, Method, StatusCode, redirect};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::watch;

pub(crate) use address::is_safe;
pub use address::{NotFound, Place};
pub use config::{Config, SignUps};
pub use failure::{Failure, Kind};
pub(crate) use live::person_in;
pub use live::{Ended, Live, News, Presence};
pub use login::Login;
pub use reach::{Reach, Socket};

/// How long to try to connect, and to wait for more of an answer that's stopped coming.
const CONNECT: Duration = Duration::from_secs(10);
const SILENCE: Duration = Duration::from_secs(30);
/// For all of a form with files in it.
const UPLOAD: Duration = Duration::from_secs(600);
/// What Settings → Devices knows this app by.
#[cfg(windows)]
const NAME: &str = concat!("VoicawDesktop/", env!("CARGO_PKG_VERSION"), " (Windows)");
#[cfg(not(windows))]
const NAME: &str = concat!("VoicawDesktop/", env!("CARGO_PKG_VERSION"), " (Linux)");
const RENEWED: &str = "x-voicaw-token";

/// Work on the network, for as long as somebody has this.
pub(crate) struct Stops<T>(pub tokio::task::JoinHandle<T>);

impl<T> Drop for Stops<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Where requests run: one thread is plenty for waiting. What's heavy goes to [`heavy`].
pub(crate) fn network() -> &'static Runtime {
    static NETWORK: LazyLock<Runtime> = LazyLock::new(|| {
        Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("network")
            .enable_io()
            .enable_time()
            .build()
            .expect("the system starts a thread")
    });
    &NETWORK
}

/// Holds this thread up until it's done: one that may be.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn wait_for<T>(work: impl Future<Output = T>) -> T {
    network().block_on(work)
}

/// Runs what would hold a thread up on one of its own.
pub(crate) async fn heavy<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    network().spawn_blocking(work).await.unwrap_or_else(|stopped| {
        // It's never cancelled, so it panicked: so do we, as if it had run here.
        std::panic::resume_unwind(stopped.into_panic())
    })
}

fn client(place: &Place) -> ClientBuilder {
    Client::builder()
        .user_agent(NAME)
        .https_only(place.is_encrypted())
        // Ours never sends anybody elsewhere: that's a hotel's login page or the like.
        .redirect(redirect::Policy::none())
        .connect_timeout(CONNECT)
}

/// A server, and who's logged in to it on this device. Copies are the same one.
#[derive(Clone)]
pub struct Server(Arc<Inner>);

struct Inner {
    place: Place,
    client: Client,
    /// For [`Live`]: made with the first.
    upgrading: OnceLock<Option<Client>>,
    reach: watch::Sender<Reach>,
    login: watch::Sender<Option<Login>>,
}

/// A question for the server.
#[must_use]
pub struct Request {
    server: Server,
    method: Method,
    path: String,
    body: Option<Result<Vec<u8>, serde_json::Error>>,
    /// What's between the parts of the body, if that's a form with files.
    between: Option<String>,
    login: Option<Login>,
}

impl Server {
    /// Reads the system's certificates, which takes some milliseconds. None if there are none to use.
    pub fn new(place: Place, login: Option<Login>) -> Option<Self> {
        let client = client(&place).read_timeout(SILENCE).build().ok()?;
        Some(Self(Arc::new(Inner {
            place,
            client,
            upgrading: OnceLock::new(),
            reach: watch::Sender::default(),
            login: watch::Sender::new(login),
        })))
    }

    pub fn place(&self) -> &Place {
        &self.0.place
    }

    pub fn login(&self) -> Option<Login> {
        self.0.login.borrow().clone()
    }

    /// From now on requests are sent as this login, or logged out.
    pub fn set_login(&self, login: Option<Login>) {
        self.0.login.send_replace(login);
    }

    /// Hears of every change of the login, renewals too: each has to be kept, as the one before runs out.
    pub fn logins(&self) -> watch::Receiver<Option<Login>> {
        self.0.login.subscribe()
    }

    /// Whether it can be reached, as far as anybody's tried.
    pub fn reach(&self) -> watch::Receiver<Reach> {
        self.0.reach.subscribe()
    }

    fn set_socket(&self, socket: Socket) {
        self.0.reach.send_if_modified(|reach| reach.set_socket(socket));
    }

    /// One that doesn't put many requests on one connection, as a websocket needs its own, and that waits as long as it's
    /// told to.
    fn upgrading(&self) -> Option<&Client> {
        let make = || client(&self.0.place).http1_only().build().ok();
        self.0.upgrading.get_or_init(make).as_ref()
    }

    /// `path`: after `/api/`.
    pub fn ask(&self, method: Method, path: impl Into<String>) -> Request {
        Request {
            server: self.clone(),
            method,
            path: path.into(),
            body: None,
            between: None,
            login: self.login(),
        }
    }

    pub fn get(&self, path: impl Into<String>) -> Request {
        self.ask(Method::GET, path)
    }

    pub fn post(&self, path: impl Into<String>, body: &impl Serialize) -> Request {
        self.ask(Method::POST, path).with(body)
    }

    /// A login the server renewed, unless somebody's logged out or in since the request was sent.
    fn renew(&self, sent: Option<&Login>, headers: &HeaderMap) {
        let renewed = headers.get(RENEWED).and_then(|token| Login::read(token.to_str().ok()?));
        let (Some(sent), Some(renewed)) = (sent, renewed) else { return };
        self.0.login.send_if_modified(|now| {
            let is_ours = now.as_ref() == Some(sent) && renewed.session == sent.session;
            if is_ours {
                *now = Some(renewed);
            }
            is_ours
        });
    }
}

impl Request {
    pub fn with(mut self, body: &impl Serialize) -> Self {
        self.body = Some(serde_json::to_vec(body));
        self
    }

    /// With a form that has files in it instead. `between`: its parts.
    pub(crate) fn with_form(mut self, between: &str, form: Vec<u8>) -> Self {
        (self.body, self.between) = (Some(Ok(form)), Some(between.to_owned()));
        self
    }

    /// Sent as this login whatever happens meanwhile, or as nobody: logging in is asked logged out, and
    /// logging out as who's leaving.
    pub fn as_login(mut self, login: Option<Login>) -> Self {
        self.login = login;
        self
    }

    /// Its answer. It's sent even if nobody waits for that any more.
    pub async fn send<T: DeserializeOwned + Send + 'static>(self) -> Result<T, Failure> {
        match network().spawn(self.run()).await {
            Ok(answer) => serde_json::from_value(answer?).map_err(|_| Failure::of(Kind::Offline)),
            Err(_) => Err(Failure::of(Kind::Offline)),
        }
    }

    /// Only whether it worked.
    pub async fn done(self) -> Result<(), Failure> {
        self.send::<Value>().await.map(drop)
    }

    async fn run(self) -> Result<Value, Failure> {
        let reach = self.server.clone();
        // Without what's asked after it, which may be what somebody searches for.
        let path = self.path.split(['?', '#']).next().unwrap_or_default();
        let asked = format!("{} /{path}", self.method);
        let answer = self.asked().await.map_err(|failure| Failure { asked, ..failure });
        let kind = answer.as_ref().map_err(|failure| failure.kind);
        if kind != Err(Kind::Timeout) {
            let is_silent = kind == Err(Kind::Offline);
            reach.0.reach.send_if_modified(|reach| reach.set_silent(is_silent));
        }
        answer
    }

    async fn asked(self) -> Result<Value, Failure> {
        let Self { server, method, path, body, between, login } = self;
        let url = server.place().api().join(&path).map_err(|_| Failure::of(Kind::Rejected))?;
        // Files take longer to send than an answer may.
        let mut request = match (&between, server.upgrading()) {
            (Some(_), Some(client)) => client.request(method, url).timeout(UPLOAD),
            _ => server.0.client.request(method, url),
        };
        if let Some(login) = &login {
            request = request.header(AUTHORIZATION, login.header());
        }
        if let Some(body) = body {
            let body = body.map_err(|_| Failure::of(Kind::Rejected))?;
            let kind = match between {
                Some(between) => format!("multipart/form-data; boundary={between}"),
                None => "application/json".to_owned(),
            };
            request = request.header("content-type", kind).body(body);
        }
        let answer = request.send().await.map_err(|error| Failure::unanswered(&error))?;
        let status = answer.status();
        server.renew(login.as_ref(), answer.headers());
        let body = answer.bytes().await.map_err(|error| Failure::unanswered(&error))?;
        if status == StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }
        let body = serde_json::from_slice(&body);
        if status.is_success() {
            // Not from our server, if it isn't JSON.
            return body.map_err(|_| Failure::of(Kind::Offline));
        }
        Err(Failure::answered(status.as_u16(), body.unwrap_or_default()))
    }
}
