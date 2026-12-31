//! A video in the window: its pictures only. Its controls go over it (`clip.rs`).

use std::env::consts::EXE_SUFFIX;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    App, Bounds, Context, Corners, Entity, EventEmitter, Global, Pixels, Render, RenderImage,
    WeakEntity, Window, WindowId, canvas, point, prelude::*, px, size,
};
use voicaw_client::attachment::{Stream, Want, Wanted, wanted};
use voicaw_sound::{Playing, Sound, Speakers};
use voicaw_video::{Error, Failed, Player, Size, Status, Video};

use crate::look::Looks;
use crate::{bench, ui};

/// How far on it's drawn again, whatever there is to see.
const TIME: Duration = Duration::from_millis(250);

/// Decodes them, in a process of its own. It's beside this program.
pub fn decoder() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(format!("voicaw-decoder{EXE_SUFFIX}")))
}

/// A file for a decoder to read, without another copy of it.
pub struct Shared(pub Arc<Vec<u8>>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Where all that the app plays is heard, and what a call's microphone is told of it.
#[derive(Clone, Default)]
pub struct Heard {
    pub sound: Sound,
    pub playing: Playing,
}

impl Global for Heard {}

/// Opens speakers for a player: the chosen ones, or else the system's. What's played is taken out of what
/// a call's microphone hears.
pub fn speakers(sound: Sound, chosen: Option<String>, playing: Playing) -> voicaw_video::Speakers {
    Box::new(move |fill| {
        let speakers = Speakers::open(&sound, chosen.as_deref(), &playing, fill).ok()?;
        Some(Box::new(speakers))
    })
}

/// Opens a file to be played, on a thread that may wait for it: with the graphics card or not, for as long as it's
/// wanted.
pub type Opens = Arc<dyn Fn(bool, &Want) -> Result<Video<Box<dyn Stream>>, Error> + Send + Sync>;

/// What `decoder` and a file make.
pub fn open(file: Box<dyn Stream>, graphics_card: bool) -> Result<Video<Box<dyn Stream>>, Error> {
    Video::open(&decoder().map_err(Error::Stopped)?, file, graphics_card)
}

/// The one that plays: another one that starts stops it.
pub struct Plays(WeakEntity<VideoView>);

impl Global for Plays {}

/// How it's going isn't what it was.
pub struct Changed;

pub struct VideoView {
    opens: Opens,
    /// None while nobody plays it: then it's only a picture, without a process that decodes it.
    player: Option<(Player, Wanted)>,
    /// How it was, without one.
    last: Status,
    picture: Option<(Arc<RenderImage>, Size)>,
    /// It only wants its first picture.
    is_peeking: bool,
    /// The window where it looks for the next picture at the next frame.
    looking: Option<WindowId>,
    corners: Corners<Pixels>,
    /// From 0 to 1.
    loud: f32,
    /// Its loudness, if it isn't the one of messages' videos. Then it doesn't stop those either, nor they it.
    own: Option<f32>,
    /// Where it was when it was drawn.
    drawn: Duration,
}

impl EventEmitter<Changed> for VideoView {}

impl VideoView {
    /// Nothing's opened until it's to be played, or looked into.
    pub fn new(opens: Opens, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            if let Some((picture, _)) = this.picture.take() {
                cx.drop_image(picture, None);
            }
        })
        .detach();
        let last = Status {
            about: None,
            at: Duration::ZERO,
            playing: false,
            waiting: false,
            ended: false,
            failed: None,
        };
        Self {
            opens,
            player: None,
            last,
            picture: None,
            is_peeking: false,
            looking: None,
            corners: Corners::default(),
            loud: cx.settings().video_loudness.heard(),
            own: None,
            drawn: Duration::ZERO,
        }
    }

    /// One that somebody else steers, as loud as they say. It's opened at once, there.
    pub fn steered(opens: Opens, from: Duration, loud: f32, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(opens, cx);
        (this.loud, this.own, this.last.at) = (loud, Some(loud), from);
        this.wake(cx);
        this
    }

    pub fn set_own_loudness(&mut self, loud: f32) {
        self.own = Some(loud);
        self.hear(loud);
    }

    fn hear(&mut self, loud: f32) {
        if self.loud != loud
            && let Some((player, _)) = &self.player
        {
            self.loud = loud;
            player.set_volume(loud);
        }
    }

    /// How round they are.
    pub fn set_corners(&mut self, corners: Corners<Pixels>) {
        self.corners = corners;
    }

    /// The parts of it that needn't be fetched, from 0 to 1.
    pub fn here(&self) -> Vec<(f32, f32)> {
        self.player.as_ref().map(|(_, wanted)| wanted.here()).unwrap_or_default()
    }

    pub fn status(&self) -> Status {
        self.player.as_ref().map_or(self.last, |(player, _)| player.status())
    }

    pub fn has_picture(&self) -> bool {
        self.picture.is_some()
    }

    /// Its first picture, and how large and long it is.
    pub fn peek(&mut self, cx: &mut Context<Self>) {
        if self.player.is_none() {
            self.is_peeking = true;
            self.wake(cx);
        }
    }

    pub fn play(&mut self, cx: &mut Context<Self>) {
        self.claim(cx);
        if let Some((player, _)) = &self.player {
            player.play();
        }
        cx.emit(Changed);
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        if let Some((player, _)) = &self.player {
            player.pause();
        }
        cx.emit(Changed);
    }

    pub fn seek(&mut self, to: Duration, cx: &mut Context<Self>) {
        self.claim(cx);
        if let Some((player, _)) = &self.player {
            player.seek(to);
        }
        cx.emit(Changed);
    }

    /// The last one that was started.
    pub fn is_the_one(this: &Entity<Self>, cx: &App) -> bool {
        cx.try_global::<Plays>().is_some_and(|Plays(one)| *one == this.downgrade())
    }

    /// Opened, and the only one.
    fn claim(&mut self, cx: &mut Context<Self>) {
        self.is_peeking = false;
        if self.own.is_some() {
            self.wake(cx);
            return;
        }
        let this = cx.weak_entity();
        if let Some(Plays(before)) = cx.try_global::<Plays>()
            && *before != this
        {
            // Fails only if it's gone.
            let _ = before.clone().update(cx, |before, cx| before.rest(cx));
        }
        cx.set_global(Plays(this));
        self.wake(cx);
    }

    fn wake(&mut self, cx: &mut Context<Self>) {
        if self.player.is_some() {
            return;
        }
        let (wanted, want) = wanted();
        let opens = self.opens.clone();
        let Heard { sound, playing } = cx.default_global::<Heard>().clone();
        let (changed, mut changes) = unbounded();
        let player = Player::new(
            move |graphics_card| opens(graphics_card, &want),
            speakers(sound, None, playing),
            move || drop(changed.unbounded_send(())),
        );
        let Ok(player) = player else {
            self.last.failed = Some(Failed::Stopped);
            return;
        };
        self.loud = self.own.unwrap_or_else(|| cx.settings().video_loudness.heard());
        player.set_volume(self.loud);
        if !self.last.at.is_zero() && !self.last.ended {
            player.seek(self.last.at);
        }
        self.player = Some((player, wanted));
        // Until the player's gone.
        cx.spawn(async move |this, cx| {
            while changes.next().await.is_some() {
                let changed = this.update(cx, |_, cx| {
                    cx.emit(Changed);
                    cx.notify();
                });
                if changed.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// It stays where it is, as a picture.
    fn rest(&mut self, cx: &mut Context<Self>) {
        if self.player.is_some() {
            let playing = false;
            self.last = Status { playing, waiting: false, ..self.status() };
            self.player = None;
            cx.emit(Changed);
            cx.notify();
        }
    }

    /// Takes the picture that's due, if there's a new one. While it plays it looks again at every frame, and
    /// the window's only drawn when there was one.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hear(self.own.unwrap_or_else(|| cx.settings().video_loudness.heard()));
        let Some((player, _)) = &self.player else { return };
        if let Some(picture) = player.picture(Instant::now()) {
            let (at, size) = (picture.at, picture.size);
            if let Some(image) = ui::image(picture.pixels, size.width, size.height) {
                if let Some((old, _)) = self.picture.replace((image, size)) {
                    // It would stay in the graphics card for a while, and there are many. It may have been in another window.
                    cx.drop_image(old, Some(window));
                } else {
                    cx.emit(Changed);
                }
                cx.notify();
                window.on_next_frame(move |_, _| bench::picture(at));
            }
        }
        let status = player.status();
        // Its time goes on without a new picture too: there may be none.
        if status.at.abs_diff(self.drawn) >= TIME {
            self.drawn = status.at;
            cx.notify();
        }
        let window_id = window.window_handle().window_id();
        if self.is_peeking && (self.picture.is_some() || status.failed.is_some()) {
            self.is_peeking = false;
            self.rest(cx);
        } else if status.playing && !status.waiting && self.looking != Some(window_id) {
            self.looking = Some(window_id);
            // It would keep itself, and its sound, as long as it plays.
            let this = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                // Fails only if it's gone.
                let _ = this.update(cx, |this, cx| {
                    this.looking = None;
                    this.look(window, cx);
                });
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
        // Not where there's something beside it.
        let is_all = |shown: Pixels, all: Pixels| (shown - all).abs() < px(1.5);
        let is_whole = is_all(place.size.width, bounds.size.width)
            && is_all(place.size.height, bounds.size.height);
        let corners = if is_whole { self.corners } else { Corners::default() };
        // Fails only when the graphics card has no room: the next one may fit.
        let place = if is_whole { bounds } else { place };
        let _ = window.paint_image(place, place, corners, image.clone(), 0, false);
    }
}

impl Render for VideoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.look(window, cx);
        let (this, painted) = (cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                let pixels = |length: Pixels| {
                    (f32::from(length) * window.scale_factor()).round().max(1.) as u32
                };
                let most =
                    Size { width: pixels(bounds.size.width), height: pixels(bounds.size.height) };
                if let Some((player, _)) = &this.read(cx).player {
                    player.fit(most);
                }
            },
            move |bounds, (), window, cx| painted.read(cx).paint(bounds, window),
        )
        .size_full()
    }
}
