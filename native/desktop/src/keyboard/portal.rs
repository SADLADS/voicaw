//! Shortcuts from the system (its GlobalShortcuts portal), which asks the person, who may choose other keys.

use std::collections::HashMap;
use std::io;
use std::thread;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::executor::block_on;
use futures::future::{Either, select};
use futures::{StreamExt, pin_mut};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message, MessageStream, Result, connection::Builder, message, proxy};

use super::super::{Command, Heard, OnHeard, Wanted};
use crate::keys::Shortcut;
use crate::{App, Place};

/// The system may have to start what does it first. Not how long the person has.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
const NAME: &str = "org.freedesktop.portal.Desktop";

pub(super) type Commands = UnboundedSender<Command>;

type About<'a> = HashMap<&'a str, Value<'a>>;

#[proxy(
    interface = "org.freedesktop.portal.GlobalShortcuts",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop",
    gen_blocking = false
)]
trait Portal {
    fn create_session(&self, options: About<'_>) -> Result<zbus::zvariant::OwnedObjectPath>;
    fn bind_shortcuts(
        &self,
        session: &ObjectPath<'_>,
        shortcuts: &[(&str, About<'_>)],
        parent_window: &str,
        options: About<'_>,
    ) -> Result<zbus::zvariant::OwnedObjectPath>;
}

/// Says which app this is, for one that isn't in a sandbox.
#[proxy(
    interface = "org.freedesktop.host.portal.Registry",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop",
    gen_blocking = false
)]
trait Registry {
    fn register(&self, app: &str, options: About<'_>) -> Result<()>;
}

pub(super) fn start(app: App, place: Place, on_heard: OnHeard) -> io::Result<Commands> {
    let (commands, received) = unbounded();
    let run = move || block_on(run(&app, &place, received, &on_heard));
    thread::Builder::new().name("shortcuts".into()).spawn(run)?;
    Ok(commands)
}

async fn run(
    app: &App,
    place: &Place,
    mut commands: UnboundedReceiver<Command>,
    on_heard: &OnHeard,
) {
    let mut command = commands.next().await;
    while let Some(Command::Shortcuts(wanted, answer)) = command {
        let hears = async {
            // The system can't be asked whether it would.
            let wanted: Vec<_> = wanted.into_iter().filter(|wanted| !wanted.only_try).collect();
            // Whoever asked may have stopped waiting for the answer.
            if wanted.is_empty() {
                let _ = answer.send(Vec::new());
                return;
            }
            match Session::new(app, place, &wanted).await {
                Ok((mut session, missing)) => {
                    let _ = answer.send(missing);
                    session.hear(on_heard).await;
                }
                // There's no such portal, or the person said no.
                Err(_) => {
                    let _ = answer.send(wanted.into_iter().map(|wanted| wanted.name).collect());
                }
            }
        };
        pin_mut!(hears);
        // Others end these, even while the person's still being asked: without its connection, so does the session.
        command = match select(commands.next(), hears).await {
            Either::Left((command, _)) => command,
            Either::Right(((), next)) => next.await,
        };
    }
}

struct Session {
    /// All it says, in one, from before it's asked anything.
    said: MessageStream,
    path: String,
}

impl Session {
    /// With the names of those the person didn't want, or that have no key.
    async fn new(app: &App, place: &Place, wanted: &[Wanted]) -> Result<(Self, Vec<String>)> {
        let builder = match place {
            Place::Desktop => Builder::session()?,
            Place::Bus(address) => Builder::address(address.as_str())?,
        };
        let connection = builder.method_timeout(ANSWERS_WITHIN).build().await?;
        let rule = MatchRule::builder().msg_type(message::Type::Signal).sender(NAME)?.build();
        let mut said = MessageStream::for_match_rule(rule, &connection, None).await?;
        // Older ones don't have this, and work it out.
        let _ = RegistryProxy::new(&connection).await?.register(&app.id, HashMap::new()).await;
        let portal = PortalProxy::new(&connection).await?;

        let options = HashMap::from([
            ("handle_token", Value::from("voicaw_session")),
            ("session_handle_token", Value::from("voicaw")),
        ]);
        let request = portal.create_session(options).await?;
        let mut created = answer(&mut said, &request).await?;
        let path = created.remove("session_handle").ok_or(zbus::Error::InvalidReply)?;
        let path = String::try_from(path)?;

        let shortcuts: Vec<_> = wanted
            .iter()
            .map(|wanted| {
                let about = HashMap::from([
                    ("description", Value::from(wanted.about.as_str())),
                    ("preferred_trigger", Value::from(written(&wanted.shortcut))),
                ]);
                (wanted.name.as_str(), about)
            })
            .collect();
        let options = HashMap::from([("handle_token", Value::from("voicaw_shortcuts"))]);
        let session = ObjectPath::try_from(path.as_str())?;
        let request = portal.bind_shortcuts(&session, &shortcuts, "", options).await?;
        let mut bound = answer(&mut said, &request).await?;
        let bound: Vec<(String, HashMap<String, OwnedValue>)> = match bound.remove("shortcuts") {
            Some(bound) => bound.try_into()?,
            None => Vec::new(),
        };
        let has_key = |about: &HashMap<String, OwnedValue>| {
            let key = about.get("trigger_description").map(<&str>::try_from);
            !matches!(key, Some(Ok("")))
        };
        let missing = wanted
            .iter()
            .filter(|wanted| {
                !bound.iter().any(|(name, about)| *name == wanted.name && has_key(about))
            })
            .map(|wanted| wanted.name.clone())
            .collect();
        Ok((Self { said, path }, missing))
    }

    /// Until the system ends it.
    async fn hear(&mut self, on_heard: &OnHeard) {
        while let Some(Ok(message)) = self.said.next().await {
            let (header, body) = (message.header(), message.body());
            match header.member().map(|member| member.as_str()) {
                Some("Activated") => {
                    type Activated<'a> = (ObjectPath<'a>, String, u64, HashMap<String, OwnedValue>);
                    if let Ok((session, name, _, _)) = body.deserialize::<Activated<'_>>()
                        && session.as_str() == self.path
                    {
                        on_heard(Heard::Shortcut(name));
                    }
                }
                Some("Closed") if header.path().is_some_and(|it| it.as_str() == self.path) => {
                    return;
                }
                _ => {}
            }
        }
    }
}

/// What it says to a request, when it's done.
async fn answer(
    said: &mut MessageStream,
    request: &ObjectPath<'_>,
) -> Result<HashMap<String, OwnedValue>> {
    let is_it = |message: &Message| {
        let header = message.header();
        header.path() == Some(request)
            && header.member().is_some_and(|member| member.as_str() == "Response")
    };
    while let Some(message) = said.next().await {
        let message = message?;
        if is_it(&message) {
            let (refused, answer): (u32, HashMap<String, OwnedValue>) =
                message.body().deserialize()?;
            return if refused == 0 { Ok(answer) } else { Err(zbus::Error::InvalidReply) };
        }
    }
    Err(zbus::Error::InvalidReply)
}

/// As the system writes them: "CTRL+SHIFT+m".
fn written(shortcut: &Shortcut) -> String {
    let held = [
        (shortcut.control, "CTRL+"),
        (shortcut.alt, "ALT+"),
        (shortcut.shift, "SHIFT+"),
        (shortcut.meta, "LOGO+"),
    ];
    let held = held.iter().filter(|(held, _)| *held).map(|(_, name)| *name);
    held.collect::<String>() + &shortcut.key.keysym()
}
