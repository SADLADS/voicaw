//! Pictures of ours, a camera's or a screen's, on their way to the others and to our own window.

use std::sync::{Arc, OnceLock};

use futures::StreamExt;
use futures::stream::{BoxStream, unfold};
use tokio::sync::mpsc::{Receiver, Sender, channel};
use tokio::sync::oneshot;
use voicaw_call::{I420Buffer, Shown, VideoBuffer};

/// Empty until the first picture says how large they are.
pub(super) type Shows = Arc<OnceLock<Shown>>;

/// On the thread of whatever takes them.
pub(super) struct Sends {
    shown: Shows,
    own: Sender<I420Buffer>,
    first: Option<oneshot::Sender<(u32, u32)>>,
}

pub(super) struct Sent {
    shown: Shows,
    own: Receiver<I420Buffer>,
    size: oneshot::Receiver<(u32, u32)>,
}

pub(super) fn sending(shown: &Shows) -> (Sends, Sent) {
    let (own, pictures) = channel(1);
    let (first, size) = oneshot::channel();
    let sends = Sends { shown: shown.clone(), own, first: Some(first) };
    (sends, Sent { shown: shown.clone(), own: pictures, size })
}

impl Sends {
    pub fn next(&mut self, mut picture: I420Buffer) {
        if let Some(first) = self.first.take() {
            let _ = first.send((picture.width(), picture.height()));
        }
        if let Some(shown) = self.shown.get() {
            picture = shown.show(picture);
        }
        // Without room for it the last one hasn't been drawn yet.
        let _ = self.own.try_send(picture);
    }
}

impl Sent {
    /// Has them sent, unless they are already, and gives them for our own window. None if there are none, or the call doesn't
    /// take them.
    pub async fn show<E>(
        self,
        show: impl AsyncFnOnce((u32, u32)) -> Result<Shown, E>,
    ) -> Option<BoxStream<'static, I420Buffer>> {
        if self.shown.get().is_none() {
            let new = show(self.size.await.ok()?).await.ok()?;
            drop(self.shown.set(new));
        }
        Some(unfold(self.own, async |mut from| Some((from.recv().await?, from))).boxed())
    }
}
