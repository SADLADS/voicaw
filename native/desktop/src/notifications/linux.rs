//! Notifications over D-Bus (the Desktop Notifications Specification), which every Linux desktop has.

use std::collections::HashMap;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::executor::block_on;
use futures::future::{Either, select};
use futures::stream::BoxStream;
use futures::{FutureExt, StreamExt, pin_mut};
use zbus::zvariant::Value;
use zbus::{
    Connection, MatchRule, Message, MessageStream, Result, connection::Builder, message, proxy,
};

use super::{Clicked, Command, Notification};
use crate::{App, Picture, Place};

/// The desktop may have to start what shows them first.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
/// Clicking the notification itself, not a button on it.
const CLICK: &str = "default";
const NAME: &str = "org.freedesktop.Notifications";

pub(super) type Commands = UnboundedSender<Command>;

pub(super) fn channel() -> (Commands, UnboundedReceiver<Command>) {
    unbounded()
}

pub(super) fn send(commands: &Commands, command: Command) {
    // Fails only when the thread's gone, which it isn't before `Commands` is.
    let _ = commands.unbounded_send(command);
}

#[proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications",
    gen_blocking = false
)]
trait Server {
    #[expect(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces: u32,
        app_icon: &str,
        title: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expires: i32,
    ) -> Result<u32>;
    fn close_notification(&self, id: u32) -> Result<()>;
    fn get_capabilities(&self) -> Result<Vec<String>>;
}

struct Shown {
    id: u32,
    tag: Option<String>,
    opens: String,
    token: Option<String>,
}

struct Desktop {
    server: ServerProxy<'static>,
    /// All it says, in one: a click's token comes just before the click. Ends when it stops, as the next to
    /// show notifications counts them from the start again.
    said: BoxStream<'static, Message>,
    /// It reads the text as a kind of HTML.
    markup: bool,
    shown: Vec<Shown>,
}

pub(super) fn run(
    app: &App,
    place: &Place,
    mut commands: UnboundedReceiver<Command>,
    clicked: Box<dyn Fn(Clicked) + Send + Sync>,
) {
    block_on(async {
        let mut desktop: Option<Desktop> = None;
        loop {
            let said = async {
                match &mut desktop {
                    Some(desktop) => desktop.said.next().await,
                    None => std::future::pending().await,
                }
            }
            .fuse();
            pin_mut!(said);
            let next = match select(commands.next(), said).await {
                Either::Left((command, _)) => Either::Left(command),
                Either::Right((message, _)) => Either::Right(message),
            };
            let done = match next {
                Either::Left(None) => return,
                Either::Left(Some(Command::Show(notification))) => {
                    show(&mut desktop, app, place, notification).await
                }
                Either::Left(Some(Command::Close(tag))) => match &mut desktop {
                    Some(desktop) => desktop.close(&tag).await,
                    None => Ok(()),
                },
                Either::Right(Some(message)) => {
                    if let Some(click) = desktop.as_mut().and_then(|it| it.hear(&message)) {
                        clicked(click);
                    }
                    Ok(())
                }
                // The next notification connects again.
                Either::Right(None) => {
                    desktop = None;
                    Ok(())
                }
            };
            // It said no, or nothing shows them. There's nobody to tell.
            if let Err(zbus::Error::InputOutput(_)) = done {
                desktop = None;
            }
        }
    });
}

async fn show(
    desktop: &mut Option<Desktop>,
    app: &App,
    place: &Place,
    notification: Notification,
) -> Result<()> {
    if desktop.is_none() {
        *desktop = Some(Desktop::connect(place).await?);
    }
    match desktop {
        Some(desktop) => desktop.show(app, notification).await,
        None => Ok(()),
    }
}

impl Desktop {
    async fn connect(place: &Place) -> Result<Self> {
        let builder = match place {
            Place::Desktop => Builder::session()?,
            Place::Bus(address) => Builder::address(address.as_str())?,
        };
        let connection: Connection = builder.method_timeout(ANSWERS_WITHIN).build().await?;
        let rule = MatchRule::builder()
            .msg_type(message::Type::Signal)
            .sender(NAME)?
            .interface(NAME)?
            .build();
        let said = MessageStream::for_match_rule(rule, &connection, None).await?;
        let server = ServerProxy::new(&connection).await?;
        let markup = server.get_capabilities().await?.iter().any(|can| can == "body-markup");
        // Only now, as asking may have started it.
        let mut changes = server.inner().receive_owner_changed().await?;
        let stopped = async move { changes.next().await };
        let said =
            said.filter_map(async |message| message.ok()).take_until(Box::pin(stopped)).boxed();
        Ok(Self { server, said, markup, shown: Vec::new() })
    }

    async fn show(&mut self, app: &App, notification: Notification) -> Result<()> {
        // Taken down and shown again: a desktop that only changes the old one doesn't bring it up again.
        if let Some(tag) = &notification.tag {
            self.close(tag).await?;
        }
        let mut hints = HashMap::from([
            ("desktop-entry", Value::from(app.id.as_str())),
            ("suppress-sound", Value::from(true)),
        ]);
        if let Some(Picture { width, height, pixels }) = &notification.picture {
            let (width, height) = (*width as i32, *height as i32);
            let solid = true;
            let (bits, channels) = (8, 4);
            let picture =
                (width, height, width * channels, solid, bits, channels, pixels.as_slice());
            hints.insert("image-data", Value::from(picture));
        }
        let body = if self.markup { plain(&notification.body) } else { notification.body };
        let actions = [CLICK, &notification.open_label];
        let server = &self.server;
        let id = server
            .notify(&app.name, 0, "", &notification.title, &body, &actions, hints, -1)
            .await?;
        let Notification { tag, opens, .. } = notification;
        self.shown.push(Shown { id, tag, opens, token: None });
        Ok(())
    }

    async fn close(&mut self, tag: &str) -> Result<()> {
        let there = self.shown.iter().position(|shown| shown.tag.as_deref() == Some(tag));
        let Some(there) = there else { return Ok(()) };
        let shown = self.shown.swap_remove(there);
        // One that went away by itself a moment ago is an error to some.
        match self.server.close_notification(shown.id).await {
            Err(zbus::Error::MethodError(..)) => Ok(()),
            done => done,
        }
    }

    fn hear(&mut self, message: &Message) -> Option<Clicked> {
        let (header, body) = (message.header(), message.body());
        match header.member()?.as_str() {
            "ActivationToken" => {
                let (id, token): (u32, String) = body.deserialize().ok()?;
                self.shown.iter_mut().find(|shown| shown.id == id)?.token = Some(token);
                None
            }
            "ActionInvoked" => {
                let (id, action): (u32, &str) = body.deserialize().ok()?;
                let shown = self.shown.iter_mut().find(|shown| shown.id == id)?;
                let token = shown.token.take();
                (action == CLICK).then(|| Clicked { opens: shown.opens.clone(), token })
            }
            "NotificationClosed" => {
                let (id, _): (u32, u32) = body.deserialize().ok()?;
                self.shown.retain(|shown| shown.id != id);
                None
            }
            _ => None,
        }
    }
}

/// Text that means itself where it's read as HTML.
fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
