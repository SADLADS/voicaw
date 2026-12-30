//! Over D-Bus, as most desktops have it, or through the portal; and X11's own screen saver, which is all there is
//! without a desktop.

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use futures::channel::oneshot::{Receiver, Sender, channel};
use futures::executor::block_on;
use x11rb::connection::Connection as _;
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use zbus::zvariant::{OwnedObjectPath, Value};
use zbus::{Connection, Result, connection::Builder, proxy};

use crate::Place;

const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
/// Of the portal: not the computer being idle, which the screen turning off is a part of.
const IDLE: u32 = 8;

/// It's over once this is gone.
pub(super) struct Kept(#[expect(dead_code, reason = "dropping it tells the thread")] Sender<()>);

pub(super) fn keep(app: String, place: Place, why: String) -> Kept {
    let (kept, over) = channel();
    // Without a thread the screen may turn off: no reason not to go on.
    let _ = thread::Builder::new()
        .name("awake".into())
        .spawn(move || block_on(until(over, &app, &place, &why)));
    Kept(kept)
}

async fn until(over: Receiver<()>, app: &str, place: &Place, why: &str) {
    let screen = matches!(place, Place::Desktop).then(suspend).flatten();
    // If it's over by the time it's been asked, it's taken back at once.
    let asked = ask(app, place, why).await;
    let _ = over.await;
    drop(screen);
    if let Ok(asked) = asked {
        // Closing the connection, which comes next, takes it back as well.
        let _ = asked.take_back().await;
    }
}

/// For as long as the connection's there.
fn suspend() -> Option<RustConnection> {
    let (screen, _) = x11rb::connect(None).ok()?;
    screen.screensaver_query_version(1, 1).ok()?.reply().ok()?;
    screen.screensaver_suspend(1).ok()?;
    screen.flush().ok()?;
    Some(screen)
}

#[proxy(
    interface = "org.freedesktop.ScreenSaver",
    default_service = "org.freedesktop.ScreenSaver",
    default_path = "/org/freedesktop/ScreenSaver",
    gen_blocking = false
)]
trait ScreenSaver {
    fn inhibit(&self, app: &str, why: &str) -> Result<u32>;
    fn un_inhibit(&self, cookie: u32) -> Result<()>;
}

#[proxy(
    interface = "org.freedesktop.portal.Inhibit",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop",
    gen_blocking = false
)]
trait Portal {
    fn inhibit(
        &self,
        window: &str,
        what: u32,
        options: HashMap<&str, Value<'_>>,
    ) -> Result<OwnedObjectPath>;
}

enum Asked {
    Desktop(ScreenSaverProxy<'static>, u32),
    Portal(Connection, OwnedObjectPath),
}

async fn ask(app: &str, place: &Place, why: &str) -> Result<Asked> {
    let builder = match place {
        Place::Desktop => Builder::session()?,
        Place::Bus(address) => Builder::address(address.as_str())?,
    };
    let connection = builder.method_timeout(ANSWERS_WITHIN).build().await?;
    let desktop = ScreenSaverProxy::new(&connection).await?;
    if let Ok(cookie) = desktop.inhibit(app, why).await {
        return Ok(Asked::Desktop(desktop, cookie));
    }
    let options = HashMap::from([("reason", why.into())]);
    let request = PortalProxy::new(&connection).await?.inhibit("", IDLE, options).await?;
    Ok(Asked::Portal(connection, request))
}

impl Asked {
    async fn take_back(self) -> Result<()> {
        match self {
            Self::Desktop(desktop, cookie) => desktop.un_inhibit(cookie).await,
            Self::Portal(connection, request) => {
                let (service, kind) =
                    ("org.freedesktop.portal.Desktop", "org.freedesktop.portal.Request");
                connection
                    .call_method(Some(service), &request, Some(kind), "Close", &())
                    .await
                    .map(drop)
            }
        }
    }
}
