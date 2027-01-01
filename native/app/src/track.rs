//! Something that's only heard, while it's played (`useAudioPlayer.js`): a voice message, or a sound that was sent as a file.
//! One at a time.

use std::io::{Cursor, Read, Seek};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::unbounded;
use gpui::{
    App, Context, DispatchPhase, Entity, FocusHandle, Global, Hitbox, HitboxBehavior, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Task, WeakEntity,
    Window, canvas, prelude::*, px,
};
use voicaw_client::attachment::{Address, Stored, Wanted, wanted};
use voicaw_video::{Error, Failed, Player, Video};

use crate::pictures::{self, Source};
use crate::video::{Heard, Opens, Shared, decoder, speakers};

/// Times as fast as it was said.
const SPEEDS: [f64; 3] = [1., 1.5, 2.];
/// How far an arrow key goes.
const KEY: f64 = 5.;

/// The one that plays: another one that starts pauses it.
struct Plays(WeakEntity<Track>);

impl Global for Plays {}

/// Where it comes from.
pub enum Comes {
    /// All of it at once, as it's small.
    Whole(Arc<Address>),
    /// As it's played.
    Streamed(Opens),
}

enum State {
    /// Only fetched once somebody wants to hear it.
    Waiting,
    Loading {
        _task: Task<()>,
    },
    Here {
        player: Player,
        /// Gone with it, and with that whatever is still coming.
        _wanted: Option<Wanted>,
    },
    Failed,
}

/// To be observed.
pub struct Track {
    from: Comes,
    state: State,
    speed: usize,
    /// From 0 to 1.
    loud: f32,
    /// Where it's to start, in seconds, once it's here.
    at: f64,
    /// In seconds, as its message has it, and as the file does: known once it's been here.
    said: Option<f64>,
    length: Option<f64>,
    is_held: bool,
}

impl Track {
    pub fn new(from: Comes, said: Option<f64>) -> Self {
        let state = State::Waiting;
        Self { from, state, speed: 0, loud: 1., at: 0., said, length: None, is_held: false }
    }

    fn player(&self) -> Option<&Player> {
        match &self.state {
            State::Here { player, .. } => Some(player),
            _ => None,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.player().map(Player::status).is_some_and(|it| it.playing && it.failed.is_none())
    }

    /// It's to play, but there's nothing of it yet.
    pub fn is_loading(&self) -> bool {
        let is_opening = |player: &Player| {
            let status = player.status();
            status.playing && status.about.is_none() && status.failed.is_none()
        };
        matches!(self.state, State::Loading { .. }) || self.player().is_some_and(is_opening)
    }

    pub fn failed(&self) -> Option<Failed> {
        match &self.state {
            State::Failed => Some(Failed::Stopped),
            _ => self.player()?.status().failed,
        }
    }

    /// In seconds. What the file says, or else its message.
    pub fn length(&self) -> f64 {
        self.length.or(self.said).unwrap_or(0.)
    }

    /// Where it is, in seconds. Once it has ended, at its start again.
    pub fn at(&self) -> f64 {
        match self.player().map(Player::status) {
            Some(status) if status.ended => 0.,
            // It isn't there before it's open.
            Some(status) if status.about.is_some() => status.at.as_secs_f64(),
            _ => self.at,
        }
    }

    /// How far through it, from 0 to 1.
    pub fn through(&self) -> f64 {
        let length = self.length();
        if length > 0. { (self.at() / length).min(1.) } else { 0. }
    }

    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed]
    }

    pub fn change_speed(&mut self, cx: &mut Context<Self>) {
        self.speed = (self.speed + 1) % SPEEDS.len();
        if let Some(player) = self.player() {
            player.set_speed(self.speed());
        }
        cx.notify();
    }

    pub fn set_loud(&mut self, loud: f32) {
        if std::mem::replace(&mut self.loud, loud) != loud
            && let Some(player) = self.player()
        {
            player.set_volume(loud);
        }
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.is_playing() { self.pause(cx) } else { self.play(cx) }
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        if let Some(Plays(before)) = cx.try_global::<Plays>()
            && *before != this
        {
            // Fails only if its message is gone.
            let _ = before.clone().update(cx, |before, cx| before.leave(cx));
        }
        cx.set_global(Plays(this));
        match &self.state {
            State::Here { player, .. } if player.status().failed.is_none() => player.play(),
            State::Loading { .. } => {}
            State::Here { .. } | State::Waiting | State::Failed => self.load(cx),
        }
        cx.notify();
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = self.player() {
            player.pause();
        }
        cx.notify();
    }

    /// Another one was started: this one stays where it is, without a decoder waiting for it.
    fn leave(&mut self, cx: &mut Context<Self>) {
        if self.failed().is_none() {
            self.at = self.at();
            self.state = State::Waiting;
        }
        cx.notify();
    }

    /// The player says how it's going.
    fn look(&mut self, cx: &mut Context<Self>) {
        let Some(status) = self.player().map(Player::status) else { return };
        let known = status.about.and_then(|about| about.length).filter(|it| !it.is_zero());
        // Some recordings don't say: then it's known at the end.
        let known = known.or(status.ended.then_some(status.at));
        self.length = known.map(|length| length.as_secs_f64()).or(self.length);
        if status.failed.is_none() && status.about.is_some() {
            // It goes on from here if it's cut off.
            self.at = if status.ended { 0. } else { status.at.as_secs_f64() };
        }
        cx.notify();
    }

    /// Fetches it, then plays it.
    fn load(&mut self, cx: &mut Context<Self>) {
        let of = match &self.from {
            Comes::Whole(of) => of.clone(),
            Comes::Streamed(opens) => {
                let (opens, (wanted, want)) = (opens.clone(), wanted());
                let player = self.open(move |graphics_card| opens(graphics_card, &want), cx);
                let here = player.map(|player| State::Here { player, _wanted: Some(wanted) });
                self.state = here.unwrap_or(State::Failed);
                return;
            }
        };
        let coming = pictures::file(&Source::Stored(Stored::File(of)), cx);
        let task = cx.spawn(async move |this, cx| {
            let file = coming.await;
            let _ = this.update(cx, |this, cx| {
                let player = file.and_then(|file| {
                    let decoder = decoder().ok()?;
                    let open =
                        move |_| Video::open(&decoder, Cursor::new(Shared(file.clone())), false);
                    this.open(open, cx)
                });
                this.state =
                    player.map_or(State::Failed, |player| State::Here { player, _wanted: None });
                cx.notify();
            });
        });
        self.state = State::Loading { _task: task };
    }

    fn open<S: Read + Seek + Send + 'static>(
        &self,
        open: impl FnMut(bool) -> Result<Video<S>, Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Option<Player> {
        let Heard { sound, playing } = cx.default_global::<Heard>().clone();
        let (changed, mut changes) = unbounded();
        let changed = move || drop(changed.unbounded_send(()));
        let player = Player::new(open, speakers(sound, None, playing), changed).ok()?;
        cx.spawn(async move |this, cx| {
            while changes.next().await.is_some() {
                if this.update(cx, |this, cx| this.look(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        player.set_speed(self.speed());
        player.set_volume(self.loud);
        if self.at > 0. {
            player.seek(Duration::from_secs_f64(self.at));
        }
        player.play();
        Some(player)
    }

    /// `part`: how far through it, from 0 to 1. One that isn't here yet is fetched, and plays from there.
    fn seek(&mut self, part: f64, cx: &mut Context<Self>) {
        let to = part.clamp(0., 1.) * self.length();
        match &self.state {
            State::Here { player, .. } if player.status().failed.is_none() => {
                self.at = to;
                player.seek(Duration::from_secs_f64(to));
            }
            // It was here, and is only kept where it is.
            State::Waiting if self.length.is_some() => self.at = to,
            _ => {
                self.at = to;
                self.play(cx);
            }
        }
        cx.notify();
    }

    /// Whether that's one of its keys.
    pub fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let by = match event.keystroke.key.as_str() {
            "left" => -KEY,
            "right" => KEY,
            _ => return false,
        };
        let length = self.length();
        if length > 0. {
            self.seek((self.at() + by) / length, cx);
        }
        true
    }

    /// Until something looks different, `soonest` seconds of it later: None while it stands still.
    pub fn wait<V: Render>(&self, soonest: f64, cx: &Context<V>) -> Option<Task<()>> {
        let status = self.player().map(Player::status)?;
        if !status.playing || status.waiting {
            return None;
        }
        let time = Duration::from_secs_f64((soonest / self.speed()).max(0.) + 0.005);
        Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(time).await;
            let _ = view.update(cx, |_, cx| cx.notify());
        }))
    }
}

/// Over what's pressed to go somewhere in it.
pub fn along(track: &Entity<Track>, focus: &FocusHandle) -> impl IntoElement + Styled + use<> {
    let (track, focus) = (track.clone(), focus.clone());
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, over, window, _| drags(&track, &focus, over, window),
    )
}

/// Where it's pressed it goes to, and on from there while it's held, wherever the pointer is by then.
fn drags(this: &Entity<Track>, focus: &FocusHandle, over: Hitbox, window: &mut Window) {
    let bounds = over.bounds;
    let part = move |x: Pixels| f64::from((x - bounds.left()) / bounds.size.width.max(px(1.)));
    let (pressed, focus) = (this.clone(), focus.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        let is_it = event.button == MouseButton::Left && over.is_hovered(window);
        if phase == DispatchPhase::Bubble && is_it {
            // No text is selected by it.
            window.prevent_default();
            cx.stop_propagation();
            window.focus(&focus, cx);
            pressed.update(cx, |this, cx| {
                this.is_held = true;
                this.seek(part(event.position.x), cx);
            });
        }
    });
    let moved = this.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && moved.read(cx).is_held {
            cx.stop_propagation();
            moved.update(cx, |this, cx| {
                if this.player().is_some() {
                    this.seek(part(event.position.x), cx);
                }
            });
        }
    });
    let let_go = this.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx: &mut App| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            let_go.update(cx, |this, _| this.is_held = false);
        }
    });
}
