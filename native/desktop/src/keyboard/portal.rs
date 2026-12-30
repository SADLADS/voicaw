//! Shortcuts from the system (its GlobalShortcuts portal), which asks the person, who may choose other keys.

use std::collections::HashMap;
use std::io;
use std::thread;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::executor::block_on;
use futures::future::{Either, select};
use futures::{StreamExt, pin_mut};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Result, proxy};

use super::super::{Command, Heard, OnHeard, Wanted};
use crate::keys::Shortcut;
use crate::portal::{About, Portal, is_end};
use crate::{App, Place};

pub(super) type Commands = UnboundedSender<Command>;

#[proxy(
    interface = "org.freedesktop.portal.GlobalShortcuts",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop",
    gen_blocking = false
)]
trait GlobalShortcuts {
    fn create_session(&self, options: About<'_>) -> Result<OwnedObjectPath>;
    fn bind_shortcuts(
        &self,
        session: &ObjectPath<'_>,
        shortcuts: &[(&str, About<'_>)],
        parent_window: &str,
        options: About<'_>,
    ) -> Result<OwnedObjectPath>;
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
    portal: Portal,
    path: OwnedObjectPath,
}

impl Session {
    /// With the names of those the person didn't want, or that have no key.
    async fn new(app: &App, place: &Place, wanted: &[Wanted]) -> Result<(Self, Vec<String>)> {
        let (mut portal, connection) = Portal::new(app, place).await?;
        let shortcuts = GlobalShortcutsProxy::new(&connection).await?;

        let options = HashMap::from([
            ("handle_token", Value::from("voicaw_session")),
            ("session_handle_token", Value::from("voicaw")),
        ]);
        let request = shortcuts.create_session(options).await?;
        let path = portal.session(&request).await?;

        let asked: Vec<_> = wanted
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
        let request = shortcuts.bind_shortcuts(&path, &asked, "", options).await?;
        let mut bound = portal.answer(&request).await?.ok_or(zbus::Error::InvalidReply)?;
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
        Ok((Self { portal, path }, missing))
    }

    /// Until the system ends it.
    async fn hear(&mut self, on_heard: &OnHeard) {
        while let Some(Ok(message)) = self.portal.said.next().await {
            if is_end(&message, &self.path) {
                return;
            }
            let (header, body) = (message.header(), message.body());
            if header.member().is_some_and(|member| member.as_str() == "Activated") {
                type Activated<'a> = (ObjectPath<'a>, String, u64, HashMap<String, OwnedValue>);
                if let Ok((session, name, _, _)) = body.deserialize::<Activated<'_>>()
                    && session.as_str() == self.path.as_str()
                {
                    on_heard(Heard::Shortcut(name));
                }
            }
        }
    }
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
