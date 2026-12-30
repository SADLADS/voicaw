//! A screen or a window to share, where the desktop asks the person which (Wayland): an app can't see what there is.

use std::os::fd::OwnedFd;

use futures::StreamExt;
pub use zbus::Error;
use zbus::zvariant::{ObjectPath, OwnedFd as Sent, OwnedObjectPath, OwnedValue, Value};
use zbus::{Result, proxy};

use crate::portal::{About, Answer, Portal, is_end};
use crate::{App, Place};

/// Kinds of source.
const SCREENS: u32 = 1;
const WINDOWS: u32 = 2;
/// The pointer is drawn into the pictures.
const POINTER_IN_IT: u32 = 2;

#[proxy(
    interface = "org.freedesktop.portal.ScreenCast",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop",
    gen_blocking = false
)]
trait ScreenCast {
    #[zbus(property)]
    fn available_source_types(&self) -> Result<u32>;
    #[zbus(property)]
    fn available_cursor_modes(&self) -> Result<u32>;
    fn create_session(&self, options: About<'_>) -> Result<OwnedObjectPath>;
    fn select_sources(
        &self,
        session: &ObjectPath<'_>,
        options: About<'_>,
    ) -> Result<OwnedObjectPath>;
    fn start(
        &self,
        session: &ObjectPath<'_>,
        parent_window: &str,
        options: About<'_>,
    ) -> Result<OwnedObjectPath>;
    fn open_pipe_wire_remote(&self, session: &ObjectPath<'_>, options: About<'_>) -> Result<Sent>;
}

/// What the person chose.
pub struct Chosen {
    /// PipeWire, with nothing in it but this.
    pub pipewire: OwnedFd,
    pub node: u32,
    /// Its pictures come for as long as this is there.
    pub session: Session,
}

pub struct Session {
    portal: Portal,
    path: OwnedObjectPath,
}

impl Session {
    /// Waits until the desktop ends it: most have a button of their own for that.
    pub async fn ends(&mut self) {
        while let Some(Ok(message)) = self.portal.said.next().await {
            if is_end(&message, &self.path) {
                return;
            }
        }
    }
}

/// None if the person chose nothing. The dialog goes away when this is dropped.
pub async fn ask(app: &App, place: &Place) -> Result<Option<Chosen>> {
    let (mut portal, connection) = Portal::new(app, place).await?;
    let screens = ScreenCastProxy::new(&connection).await?;
    let token = |name: &'static str| ("handle_token", Value::from(name));

    let session = ("session_handle_token", Value::from("voicaw"));
    let request = screens.create_session(About::from([token("voicaw_session"), session])).await?;
    let path = portal.session(&request).await?;

    let mut options = About::from([
        token("voicaw_sources"),
        ("types", (screens.available_source_types().await? & (SCREENS | WINDOWS)).into()),
        ("multiple", false.into()),
    ]);
    // Older ones can't say, and leave it out.
    if screens.available_cursor_modes().await.is_ok_and(|modes| modes & POINTER_IN_IT != 0) {
        options.insert("cursor_mode", POINTER_IN_IT.into());
    }
    let request = screens.select_sources(&path, options).await?;
    if portal.answer(&request).await?.is_none() {
        return Ok(None);
    }

    let request = screens.start(&path, "", About::from([token("voicaw_start")])).await?;
    let Some(mut started) = portal.answer(&request).await? else { return Ok(None) };
    let streams = started.remove("streams").ok_or(zbus::Error::InvalidReply)?;
    let streams: Vec<(u32, Answer)> = OwnedValue::try_into(streams)?;
    let (node, _) = streams.first().ok_or(zbus::Error::InvalidReply)?;
    let pipewire = screens.open_pipe_wire_remote(&path, About::new()).await?.into();
    Ok(Some(Chosen { pipewire, node: *node, session: Session { portal, path } }))
}
