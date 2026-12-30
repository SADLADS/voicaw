//! Somebody's camera or screen, as it comes: each picture is made as large as it's shown, away from the window's thread.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use futures::{Stream, StreamExt};
use gpui::RenderImage;
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use voicaw_call::{Drawn, I420Buffer, Space, What};

use crate::ui;

/// Copies are the same, and equal.
#[derive(Clone)]
pub struct Sight(Arc<Inside>);

struct Inside {
    from: String,
    what: What,
    /// We see ourselves as in a mirror, but not what's written on our screen.
    is_mirrored: bool,
    /// Where it's shown. Nothing's drawn before anybody says.
    space: watch::Sender<Space>,
    last: Mutex<Option<Seen>>,
    came: watch::Sender<()>,
}

#[derive(Clone)]
pub struct Seen {
    pub image: Arc<RenderImage>,
    /// How large it came, before it was made to fit.
    pub natural: (u32, u32),
}

impl PartialEq for Sight {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Sight {}

impl fmt::Debug for Sight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} of {}", self.0.what, self.0.from)
    }
}

impl Sight {
    pub(super) fn new(from: String, what: What) -> Self {
        Self::made(from, what, false)
    }

    /// Our own camera or screen.
    pub(super) fn of_ours(own_id: String, what: What) -> Self {
        Self::made(own_id, what, what == What::Camera)
    }

    fn made(from: String, what: What, is_mirrored: bool) -> Self {
        let (space, came) = (watch::Sender::default(), watch::Sender::default());
        let last = Mutex::default();
        Self(Arc::new(Inside { from, what, is_mirrored, space, last, came }))
    }

    pub fn is_of(&self, who: &str, what: What) -> bool {
        self.0.from == who && self.0.what == what
    }

    /// It's shown as large as this from now on.
    pub fn fit(&self, space: Space) {
        self.0.space.send_if_modified(|now| std::mem::replace(now, space) != space);
    }

    /// The last picture there was.
    pub fn seen(&self) -> Option<Seen> {
        self.0.last.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Tells of each new one.
    pub fn comes(&self) -> watch::Receiver<()> {
        self.0.came.subscribe()
    }

    /// Until there are no more.
    pub(super) async fn follow(&self, mut pictures: impl Stream<Item = I420Buffer> + Unpin) {
        let mut spaces = self.0.space.subscribe();
        let mut space = *spaces.borrow_and_update();
        // Kept, as a screen on which nothing moves may send no other one for long.
        let mut last = None;
        loop {
            tokio::select! {
                picture = pictures.next() => match picture {
                    Some(picture) => last = Some(picture),
                    None => return,
                },
                // It's as old as this.
                Ok(()) = spaces.changed() => {}
            }
            space.clone_from(&spaces.borrow_and_update());
            if space == Space::default() {
                continue;
            }
            let Some(mut picture) = last.take() else { continue };
            let is_mirrored = self.0.is_mirrored;
            let drawing = spawn_blocking(move || {
                let drawn = Drawn::of(&mut picture, space);
                let drawn = if is_mirrored { drawn.mirrored() } else { drawn };
                let Drawn { natural, size, pixels } = drawn;
                (picture, natural, ui::image(pixels, size.0, size.1))
            });
            let Ok((picture, natural, image)) = drawing.await else { return };
            last = Some(picture);
            if let Some(image) = image {
                let seen = Seen { image, natural };
                *self.0.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(seen);
                self.0.came.send_replace(());
            }
        }
    }
}
