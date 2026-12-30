//! Our own camera, on its way into the call and to our own window (`startCamera` in `client/src/voice/voiceClient.js`).
//!
//! It's on only while it's sent. Whatever changes it goes one after the other, each time by what's wanted by then.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use tokio::time::sleep;
use voicaw_call::{Allowed, Call, Showing, What, picture};
use voicaw_camera::{Error, Seen};

use super::room::{Inside, Trouble, see};
use super::sending::{Shows, sending};
use super::sight::Sight;
use super::ways::OnSeen;

/// Before it's looked for again once it's gone: one that keeps failing isn't opened without end.
const AGAIN: Duration = Duration::from_millis(300);

struct On {
    /// None once it's being turned off.
    camera: Option<Box<dyn Send>>,
    chosen: Option<String>,
}

impl On {
    /// Nothing's seen after this, and its light is off.
    async fn off(mut self) {
        let camera = self.camera.take();
        let _ = spawn_blocking(move || drop(camera)).await;
    }
}

impl Drop for On {
    fn drop(&mut self) {
        // The call's over. That's waited for elsewhere.
        if let Some(camera) = self.camera.take() {
            spawn_blocking(move || drop(camera));
        }
    }
}

/// For as long as the call lasts.
pub(super) async fn film(
    call: &Call,
    id: &str,
    inside: &Arc<Inside>,
    mut allowed: watch::Receiver<Allowed>,
) -> Infallible {
    let mut wishes = inside.wishes.clone();
    let (lose, mut lost) = unbounded_channel();
    // It stays the same when another camera is chosen: the others see no gap.
    let mut shown: Option<Shows> = None;
    let mut on: Option<On> = None;
    let mut failed = None;
    loop {
        let (wished, chosen) = {
            let now = wishes.borrow_and_update();
            (now.camera.clone().filter(|it| it.call == id), now.choice.camera.clone())
        };
        let may_be = allowed.borrow_and_update().camera;
        let press = wished.map(|it| it.press).filter(|it| may_be && failed != Some(*it));
        if let Some(it) = on.take_if(|it| press.is_none() || it.chosen != chosen) {
            it.off().await;
            // It may take a while: what's wanted now?
            continue;
        }
        if press.is_none() && shown.take().is_some() {
            inside.change(|now| now.has_camera = false);
            let _ = call.stop(What::Camera).await;
            continue;
        }
        if let (Some(press), None) = (press, &on) {
            inside.change(|now| now.camera_trouble = None);
            let to = shown.get_or_insert_default().clone();
            match turn_on(call, inside, chosen, &to, lose.clone()).await {
                Ok(it) => {
                    on = Some(it);
                    inside.change(|now| now.has_camera = true);
                }
                Err(why) => {
                    failed = Some(press);
                    inside.change(|now| now.camera_trouble = Some((press, why)));
                }
            }
            continue;
        }
        tokio::select! {
            changed = wishes.changed() => if changed.is_err() {
                // Whoever's wishes these are has gone, and the call goes with them.
                std::future::pending().await
            },
            Ok(()) = allowed.changed() => {}
            Some(()) = lost.recv() => {
                if let Some(it) = on.take() {
                    it.off().await;
                }
                sleep(AGAIN).await;
                // One that was turned off while it was going.
                while lost.try_recv().is_ok() {}
            }
            else => {}
        }
    }
}

async fn turn_on(
    call: &Call,
    inside: &Arc<Inside>,
    chosen: Option<String>,
    shown: &Shows,
    lose: UnboundedSender<()>,
) -> Result<On, Trouble> {
    let (mut sends, sent) = sending(shown);
    let most = (Showing::CAMERA.width, Showing::CAMERA.height);
    // On the camera's own thread.
    let on_seen: OnSeen = Box::new(move |seen| match seen {
        Seen::Picture(it) => {
            sends.next(picture(it.size, (it.brightness, it.row), (it.colour, it.row), most));
        }
        // Fails when the call's over.
        Seen::Lost => _ = lose.send(()),
    });
    let (ways, device) = (inside.ways.clone(), chosen.clone());
    let opening = spawn_blocking(move || ways.camera(device.as_deref(), on_seen));
    let camera = opening.await.map_err(|_| Trouble::Failed)?.map_err(|why| match why {
        Error::NotAllowed => Trouble::Blocked,
        Error::NoCamera => Trouble::Missing,
        Error::Busy | Error::Other(_) => Trouble::Failed,
    })?;
    let on = On { camera: Some(camera), chosen };
    let show = async |(width, height)| {
        call.show_camera(&Showing { width, height, ..Showing::CAMERA }).await
    };
    let Some(pictures) = sent.show(show).await else {
        on.off().await;
        return Err(Trouble::Failed);
    };
    let sight = Sight::of_ours(call.own_id(), What::Camera);
    tokio::spawn(see(sight, pictures, inside.clone()));
    Ok(on)
}
