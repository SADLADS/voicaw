//! A video in the window: its pictures only. Its controls go over it.

use std::env::consts::EXE_SUFFIX;
use std::io::{self, Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    Bounds, Context, Corners, Pixels, Render, RenderImage, Window, canvas, point, prelude::*, px,
    size,
};
use voicaw_sound::{Playing, Sound, Speakers};
use voicaw_video::{Error, Player, Size, Status, Video};

use crate::{bench, ui};

/// Decodes them, in a process of its own. It's beside this program.
pub fn decoder() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(format!("voicaw-decoder{EXE_SUFFIX}")))
}

/// Where all that the app plays is heard, and what a call's microphone is told of it.
#[derive(Clone, Default)]
pub struct Heard {
    pub sound: Sound,
    pub playing: Playing,
}

impl gpui::Global for Heard {}

/// Opens speakers for a player: the chosen ones, or else the system's. What's played is taken out of what
/// a call's microphone hears.
pub fn speakers(sound: Sound, chosen: Option<String>, playing: Playing) -> voicaw_video::Speakers {
    Box::new(move |fill| {
        let speakers = Speakers::open(&sound, chosen.as_deref(), &playing, fill).ok()?;
        Some(Box::new(speakers))
    })
}

pub struct VideoView {
    player: Player,
    picture: Option<(Arc<RenderImage>, Size)>,
    /// It looks for the next picture at the next frame.
    looking: bool,
}

impl VideoView {
    /// Paused at its first picture. `open` is called on another thread, again if it's to be tried again,
    /// with whether to use the graphics card.
    pub fn new<File: Read + Seek + Send + 'static>(
        open: impl FnMut(bool) -> Result<Video<File>, Error> + Send + 'static,
        speakers: voicaw_video::Speakers,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> io::Result<Self> {
        let (changed, mut changes) = unbounded();
        let changed = move || drop(changed.unbounded_send(()));
        let player = Player::new(open, speakers, changed)?;
        cx.spawn_in(window, async move |this, cx| {
            while changes.next().await.is_some() {
                let changed = this.update_in(cx, |this, window, cx| {
                    this.look(window, cx);
                    // Its controls show how it's going.
                    cx.notify();
                });
                if changed.is_err() {
                    return;
                }
            }
        })
        .detach();
        Ok(Self { player, picture: None, looking: false })
    }

    pub fn player(&self) -> &Player {
        &self.player
    }

    pub fn status(&self) -> Status {
        self.player.status()
    }

    /// Takes the picture that's due, if there's a new one. While it plays it looks again at every frame, and
    /// the window's only drawn when there was one.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(picture) = self.player.picture(Instant::now()) {
            let (at, size) = (picture.at, picture.size);
            if let Some(image) = ui::image(picture.pixels, size.width, size.height) {
                if let Some((old, _)) = self.picture.replace((image, size)) {
                    // It would stay in the graphics card for a while, and there are many. Fails only if it isn't there.
                    let _ = window.drop_image(old);
                }
                cx.notify();
                window.on_next_frame(move |_, _| bench::picture(at));
            }
        }
        let status = self.player.status();
        if status.playing && !status.waiting && !self.looking {
            self.looking = true;
            cx.on_next_frame(window, |this, window, cx| {
                this.looking = false;
                this.look(window, cx);
            });
        }
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let Some((image, shape)) = &self.picture else { return };
        let density = window.scale_factor();
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let (across, down) = (shape.width as f32 / density, shape.height as f32 / density);
        let mut scale = (width / across).min(height / down);
        // Made to fit, but for part of a pixel: as it is, so sharp.
        if (scale - 1.).abs() * across.max(down) * density < 2. {
            scale = 1.;
        }
        let shown = size(px(across * scale), px(down * scale));
        let whole = |at: Pixels| px((f32::from(at) * density).round() / density);
        let corner = bounds.center() - point(shown.width / 2., shown.height / 2.);
        let place = Bounds::new(corner.map(whole), shown);
        // Fails only when the graphics card has no room: the next one may fit.
        let _ = window.paint_image(place, place, Corners::default(), image.clone(), 0, false);
    }
}

impl Render for VideoView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (this, painted) = (cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                let pixels = |length: Pixels| {
                    (f32::from(length) * window.scale_factor()).round().max(1.) as u32
                };
                let most =
                    Size { width: pixels(bounds.size.width), height: pixels(bounds.size.height) };
                this.read(cx).player.fit(most);
            },
            move |bounds, (), window, cx| painted.read(cx).paint(bounds, window),
        )
        .size_full()
    }
}
