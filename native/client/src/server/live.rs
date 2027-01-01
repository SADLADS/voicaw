//! The connection the server tells of everything by as it happens, for as long as somebody's logged in
//! (docs/realtime.md). What happens while it's gone isn't told again: what's on screen is asked for once it's back.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use data_encoding::BASE64;
use futures::{SinkExt, StreamExt};
use reqwest::header::{
    CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, UPGRADE,
};
use reqwest::{StatusCode, Upgraded};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role};

use super::{Login, Server, Socket, network};
use crate::encryption::random;

type Connection = WebSocketStream<Upgraded>;

const AGAIN_AFTER: Duration = Duration::from_secs(3);
const OPENS_WITHIN: Duration = Duration::from_secs(20);
/// The server forgets where somebody is unless it's told again.
const PRESENCE_EVERY: Duration = Duration::from_secs(15);
/// It says something every 30 seconds: after this long it's gone, though nothing says so.
const SILENCE: Duration = Duration::from_secs(45);
/// How soon it has to answer when it's asked whether it's there.
const ANSWERS_WITHIN: Duration = Duration::from_millis(if cfg!(test) { 500 } else { 5000 });
/// Without any input for this long, somebody's away.
const IDLE_AFTER: u64 = 10 * 60 * 1000;
/// How long somebody's said to be away who locked the computer, whatever was last typed on it.
const LOCKED: u64 = 24 * 60 * 60 * 1000;

/// Where somebody is, so that the server sends no notification of what they're looking at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Presence {
    /// The window's in front.
    pub is_visible: bool,
    pub chat: Option<String>,
    /// A second one beside it: a thread.
    pub side_chat: Option<String>,
    /// Whether this device wants notifications.
    pub wants_notifications: bool,
}

#[derive(Debug, PartialEq)]
pub enum News {
    /// As the server sent it. `presence_snapshot` is the first there is of a new connection: whatever came before
    /// it may have been missed.
    Event { kind: String, body: Value },
    /// The login's over, and so is this.
    LoggedOut(Ended),
}

/// Whom news is about: the server says it as a number, or as text (`user_status`, `user_activities`).
pub(crate) fn person_in(body: &Value) -> Option<i64> {
    let id = &body["userId"];
    id.as_i64().or_else(|| id.as_str()?.parse().ok())
}

impl News {
    /// Somebody's typing: in which chat, as this device calls it, and who.
    pub fn typing(&self) -> Option<(String, i64)> {
        let Self::Event { kind, body } = self else { return None };
        let chat = match &body["chatId"] {
            Value::String(id) => id.clone(),
            id => id.to_string(),
        };
        Some((chat, person_in(body).filter(|_| kind == "typing")?))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// On another device, or because it's too old.
    LoggedOut,
    Deleted,
    Suspended {
        reason: Option<String>,
    },
}

enum Order {
    Presence(Presence),
    /// Somebody's back who was away.
    Active,
    Check,
    Now,
}

/// When this computer was last used.
struct Used {
    /// In the app.
    here: AtomicU64,
    /// Anywhere on it, as far as the system says.
    anywhere: AtomicU64,
    is_locked: AtomicBool,
}

impl Used {
    fn new() -> Self {
        let (here, anywhere) = (AtomicU64::new(now()), AtomicU64::new(0));
        Self { here, anywhere, is_locked: AtomicBool::new(false) }
    }

    /// For how long it hasn't been: meanwhile their phones stay quiet. Whether they're shown as away only goes by the
    /// app, as today.
    fn away(&self) -> u64 {
        if self.is_locked.load(Ordering::Relaxed) {
            return LOCKED;
        }
        let last = self.here.load(Ordering::Relaxed).max(self.anywhere.load(Ordering::Relaxed));
        now().saturating_sub(last)
    }
}

/// Kept for as long as it's to stay connected.
pub struct Live {
    orders: UnboundedSender<Order>,
    used: Arc<Used>,
}

/// By the clock on the wall: sleeping counts.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn idle_in(last_input: u64) -> u64 {
    (last_input + IDLE_AFTER).saturating_sub(now()).min(IDLE_AFTER)
}

impl Live {
    /// As whoever's logged in to `server`. How it stands is in [`Server::reach`].
    pub fn start(server: &Server, presence: Presence) -> (Self, UnboundedReceiver<News>) {
        let (orders, given) = unbounded_channel();
        let (news, heard) = unbounded_channel();
        let used = Arc::new(Used::new());
        if let Some(login) = server.login() {
            let running = Running {
                server: server.clone(),
                session: login.session,
                presence,
                used: used.clone(),
                orders: given,
                news,
            };
            network().spawn(running.run());
        }
        (Self { orders, used }, heard)
    }

    fn order(&self, order: Order) {
        // Nobody's there once the login's over.
        let _ = self.orders.send(order);
    }

    pub fn set_presence(&self, presence: Presence) {
        self.order(Order::Presence(presence));
    }

    /// A key, a click, the mouse moving. It costs nothing to call it for every one.
    pub fn input(&self) {
        if idle_in(self.used.here.swap(now(), Ordering::Relaxed)) == 0 {
            self.order(Order::Active);
        }
    }

    /// For how long nothing was pressed or moved anywhere on the computer, and whether it's locked. None if the system
    /// can't say. The server's told with what's next said of where they are.
    pub fn set_computer(&self, idle: Option<(Duration, bool)>) {
        let (since, is_locked) = idle.unwrap_or((Duration::MAX, false));
        let since = u64::try_from(since.as_millis()).unwrap_or(u64::MAX);
        self.used.anywhere.store(now().saturating_sub(since), Ordering::Relaxed);
        self.used.is_locked.store(is_locked, Ordering::Relaxed);
    }

    /// Whether the connection's still there is worth asking: the window's come back, or the network has changed.
    pub fn check(&self) {
        self.order(Order::Check);
    }

    /// Tries again at once, if it's waiting to.
    pub fn try_now(&self) {
        self.order(Order::Now);
    }
}

struct Running {
    server: Server,
    /// Whose this is.
    session: String,
    presence: Presence,
    used: Arc<Used>,
    orders: UnboundedReceiver<Order>,
    news: UnboundedSender<News>,
}

/// Why a connection's over.
enum End {
    Lost,
    Ended(Ended),
    /// Nobody wants it any more.
    Dropped,
}

impl Running {
    async fn run(mut self) {
        let end = loop {
            // Another's logged in here, or nobody: it isn't ours to say so.
            let Some(login) = self.server.login().filter(|login| login.session == self.session)
            else {
                break None;
            };
            self.server.set_socket(Socket::Connecting);
            match self.connection(&login).await {
                End::Lost => {}
                End::Ended(ended) => break Some(ended),
                End::Dropped => break None,
            }
            let again = Instant::now() + AGAIN_AFTER;
            self.server.set_socket(Socket::Waiting { until: again.into_std() });
            if !self.wait(again).await {
                break None;
            }
        };
        self.server.set_socket(Socket::Off);
        if let Some(ended) = end {
            let _ = self.news.send(News::LoggedOut(ended));
        }
    }

    /// False if nobody wants to be connected any more.
    async fn wait(&mut self, until: Instant) -> bool {
        loop {
            tokio::select! {
                () = sleep_until(until) => return true,
                order = self.orders.recv() => match order {
                    None => return false,
                    Some(Order::Now) => return true,
                    Some(Order::Presence(presence)) => self.presence = presence,
                    Some(Order::Active | Order::Check) => {}
                },
            }
        }
    }

    /// While it's being opened, too, nobody may want it any more.
    async fn connection(&mut self, login: &Login) -> End {
        let server = self.server.clone();
        let mut opening = std::pin::pin!(timeout(OPENS_WITHIN, open(&server)));
        let mut connection = loop {
            tokio::select! {
                opened = &mut opening => match opened {
                    Ok(Some(connection)) => break connection,
                    _ => return End::Lost,
                },
                order = self.orders.recv() => match order {
                    None => return End::Dropped,
                    Some(Order::Presence(presence)) => self.presence = presence,
                    Some(_) => {}
                },
            }
        };
        let end = self.talk(&mut connection, login).await.unwrap_or(End::Lost);
        if matches!(end, End::Dropped) {
            let _ = timeout(ANSWERS_WITHIN, connection.close(None)).await;
        }
        end
    }

    /// `Err` if it breaks.
    async fn talk(
        &mut self,
        connection: &mut Connection,
        login: &Login,
    ) -> Result<End, tokio_tungstenite::tungstenite::Error> {
        // First where they are, so that what it tells the others is right from the start.
        connection.feed(self.presence()).await?;
        connection.feed(login.introduction()).await?;
        connection.flush().await?;
        self.server.set_socket(Socket::Online);

        let mut every = interval(PRESENCE_EVERY);
        every.set_missed_tick_behavior(MissedTickBehavior::Delay);
        every.reset();
        let mut last = (Instant::now(), now());
        let mut gone_at = Instant::now() + SILENCE;
        loop {
            tokio::select! {
                () = sleep_until(gone_at) => return Ok(End::Lost),
                message = connection.next() => {
                    gone_at = Instant::now() + SILENCE;
                    match message.transpose()? {
                        None => return Ok(End::Lost),
                        Some(Message::Text(text)) => {
                            if let Some(ended) = self.heard(&text) {
                                return Ok(End::Ended(ended));
                            }
                        }
                        Some(Message::Close(frame)) => return Ok(closed(frame)),
                        // Pings are answered by themselves, with what's sent next.
                        Some(_) => connection.flush().await?,
                    }
                }
                _ = every.tick() => {
                    connection.send(self.presence()).await?;
                    // The computer slept: the clock on the wall went on, the other didn't.
                    let slept = now().saturating_sub(last.1)
                        > last.0.elapsed().as_millis() as u64 + ANSWERS_WITHIN.as_millis() as u64;
                    last = (Instant::now(), now());
                    if slept {
                        self.ask(connection, &mut gone_at).await?;
                    }
                }
                order = self.orders.recv() => match order {
                    None => return Ok(End::Dropped),
                    Some(Order::Presence(presence)) => {
                        if presence != self.presence {
                            self.presence = presence;
                            connection.send(self.presence()).await?;
                        }
                    }
                    Some(Order::Active) => connection.send(self.presence()).await?,
                    Some(Order::Check) => self.ask(connection, &mut gone_at).await?,
                    Some(Order::Now) => {}
                },
            }
        }
    }

    /// Whether it's still there: it's given up if nothing comes soon.
    async fn ask(
        &self,
        connection: &mut Connection,
        gone_at: &mut Instant,
    ) -> Result<(), tokio_tungstenite::tungstenite::Error> {
        *gone_at = (*gone_at).min(Instant::now() + ANSWERS_WITHIN);
        connection.send(json!({ "type": "ping" }).to_string().into()).await
    }

    fn presence(&self) -> Message {
        let Presence { is_visible, chat, side_chat, wants_notifications } = &self.presence;
        let presence = json!({
            "type": "presence",
            "visible": is_visible,
            "chatId": chat,
            "sideChatId": side_chat,
            "mobile": false,
            "idleIn": idle_in(self.used.here.load(Ordering::Relaxed)),
            "awayMs": self.used.away(),
            "desktopNotifications": wants_notifications,
            // We leave out ourselves those that aren't to be shown, so it can send us encrypted chats' too.
            "reactionPushes": true,
        });
        presence.to_string().into()
    }

    /// Passes on what the server says, but for the end of the login.
    fn heard(&self, text: &str) -> Option<Ended> {
        let body: Value = serde_json::from_str(text).ok()?;
        let kind = body["type"].as_str()?;
        match kind {
            "pong" => return None,
            "session_revoked" => return Some(Ended::LoggedOut),
            "account_deleted" => return Some(Ended::Deleted),
            "account_suspended" => {
                let reason = body["reason"].as_str().filter(|reason| !reason.is_empty());
                return Some(Ended::Suspended { reason: reason.map(String::from) });
            }
            _ => {}
        }
        let kind = kind.to_owned();
        let _ = self.news.send(News::Event { kind, body });
        None
    }
}

/// The server closes it with this code if it won't have the login, but also if it's busy.
fn closed(frame: Option<CloseFrame>) -> End {
    match frame {
        Some(CloseFrame { code: CloseCode::Policy, reason })
            if !matches!(reason.as_str(), "Too many connections" | "Not identified") =>
        {
            End::Ended(Ended::LoggedOut)
        }
        _ => End::Lost,
    }
}

/// A websocket begins as a request, so it goes the way all the others do: the same certificates, the same proxy.
async fn open(server: &Server) -> Option<Connection> {
    let key = BASE64.encode(&random::<16>());
    let request = server.upgrading()?.get(server.place().socket_request()).headers(
        [
            (CONNECTION, "Upgrade".parse().ok()?),
            (UPGRADE, "websocket".parse().ok()?),
            (SEC_WEBSOCKET_VERSION, "13".parse().ok()?),
            (SEC_WEBSOCKET_KEY, key.parse().ok()?),
        ]
        .into_iter()
        .collect(),
    );
    let answer = request.send().await.ok()?;
    let accepts = answer.headers().get(SEC_WEBSOCKET_ACCEPT)?.as_bytes();
    if answer.status() != StatusCode::SWITCHING_PROTOCOLS
        || accepts != derive_accept_key(key.as_bytes()).as_bytes()
    {
        return None;
    }
    let stream = answer.upgrade().await.ok()?;
    Some(WebSocketStream::from_raw_socket(stream, Role::Client, None).await)
}

#[cfg(test)]
#[cfg(target_os = "linux")]
#[path = "live_tests.rs"]
mod tests;
