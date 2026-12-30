//! Being in a call: joining it as `Calls` orders, sending what we say, playing the others, and leaving
//! (`client/src/voice/voiceClient.js`). Without anything of the window, and all of it on a Tokio runtime.

use std::collections::{BTreeMap, HashSet};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinSet, spawn_blocking};
use tokio::time::sleep;
use voicaw_call::{Call, Event, Events, Person, Sound, Speaking, What};
use voicaw_client::calls::{Order, Room, Told};
use voicaw_client::muting::Muting;
use voicaw_client::voice::Choice;

use super::microphone;
use super::mix::{Comes, Mix};
use super::ways::Ways;

/// Before looking for speakers again when there are none.
const SPEAKERS_AGAIN: Duration = Duration::from_secs(2);

/// What somebody wants in every call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wishes {
    pub choice: Choice,
    pub muting: Muting,
    /// How loud each of the others is, if not as they come.
    pub volumes: BTreeMap<String, f32>,
    /// Of push to talk.
    pub is_key_held: bool,
    /// And the button for it.
    pub is_button_held: bool,
}

impl Wishes {
    pub(super) fn is_held(&self) -> bool {
        self.is_key_held || self.is_button_held
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Joining,
    Connected,
    /// It's lost, and comes back by itself if it can.
    Reconnecting,
}

/// Why nobody hears us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The system doesn't let us.
    Blocked,
    NoMicrophone,
    Failed,
}

/// The call this device is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Now {
    pub call: String,
    pub stage: Stage,
    pub others: Vec<Person>,
    /// Ourselves too.
    pub speaking: HashSet<String>,
    /// It's sent because somebody holds the key to talk, or has only just let it go.
    pub is_held: bool,
    /// Until there's a microphone that works.
    pub trouble: Option<Trouble>,
    /// How often there was trouble: it may be the same again.
    pub failures: usize,
}

/// What all of it has to know.
pub(super) struct Inside {
    pub(super) ways: Arc<dyn Ways>,
    pub(super) wishes: watch::Receiver<Wishes>,
    /// None between calls.
    pub(super) now: watch::Sender<Option<Now>>,
    mix: Mix,
}

impl Inside {
    pub(super) fn change(&self, change: impl FnOnce(&mut Now)) {
        self.now.send_if_modified(|now| {
            let Some(now) = now else { return false };
            let before = now.clone();
            change(now);
            *now != before
        });
    }

    pub(super) fn speaks(&self, who: &str, is_speaking: bool) {
        self.change(|now| {
            if is_speaking {
                now.speaking.insert(who.to_owned());
            } else {
                now.speaking.remove(who);
            }
        });
    }
}

/// Does what's ordered, from the first on, until nobody can order any more. `tell`: which call, and what came of it.
pub async fn run(
    (first, mut orders): (Order, UnboundedReceiver<Order>),
    ways: Arc<dyn Ways>,
    wishes: watch::Receiver<Wishes>,
    now: watch::Sender<Option<Now>>,
    tell: UnboundedSender<(String, Told)>,
) {
    let inside = Arc::new(Inside { ways, wishes, now, mix: Mix::default() });
    let mut next = Some(first);
    while let Some(mut order) = next {
        // Only the last one counts.
        while let Ok(later) = orders.try_recv() {
            order = later;
        }
        next = match order {
            Order::Leave => orders.recv().await,
            Order::Enter(room) => {
                let next = be_in(&room, &inside, &mut orders).await;
                inside.now.send_replace(None);
                match next {
                    Ok(next) => next,
                    Err(told) => {
                        // Nobody's there to be told once they've logged out.
                        let _ = tell.send((room.call, told));
                        orders.recv().await
                    }
                }
            }
        };
    }
}

/// Until there's another order, which is given, or it's over by itself.
async fn be_in(
    room: &Room,
    inside: &Arc<Inside>,
    orders: &mut UnboundedReceiver<Order>,
) -> Result<Option<Order>, Told> {
    inside.now.send_replace(Some(Now {
        call: room.call.clone(),
        stage: Stage::Joining,
        others: Vec::new(),
        speaking: HashSet::new(),
        is_held: false,
        trouble: None,
        failures: 0,
    }));
    let (address, token, key) = (room.address.clone(), room.token.clone(), room.key.clone());
    let mut joining =
        tokio::spawn(async move { Call::join(&address, &token, Some(&*key)).await.ok() });
    let joined = tokio::select! {
        biased;
        next = orders.recv() => {
            // It may just have been let in.
            tokio::spawn(async move {
                if let Ok(Some((call, _))) = joining.await {
                    let _ = call.leave().await;
                }
            });
            return Ok(next);
        }
        joined = &mut joining => joined,
    };
    let Ok(Some((call, mut events))) = joined else { return Err(Told::NotEntered) };
    let may_speak = watch::Sender::new(call.allowed().voice);
    let over = tokio::select! {
        biased;
        next = orders.recv() => Ok(next),
        end = follow(&call, &mut events, inside, &may_speak) => Err(end),
        never = microphone::speak(&call, inside, may_speak.subscribe()) => match never {},
        never = play(inside) => match never {},
    };
    // It tells the server, which may not answer. What's next needn't wait for that.
    tokio::spawn(call.leave());
    over
}

/// Takes what happens in it as it comes, until it's over by itself.
async fn follow(
    call: &Call,
    events: &mut Events,
    inside: &Arc<Inside>,
    may_speak: &watch::Sender<bool>,
) -> Told {
    // They end with this.
    let mut voices = JoinSet::new();
    let mut stage = Stage::Connected;
    loop {
        // While it's lost nobody seems to be there.
        if stage == Stage::Connected {
            let others = call.others();
            inside.change(|now| (now.stage, now.others) = (stage, others));
            let is_allowed = call.allowed().voice;
            may_speak.send_if_modified(|now| std::mem::replace(now, is_allowed) != is_allowed);
        } else {
            inside.change(|now| now.stage = stage);
        }
        match events.next().await {
            Event::Sound { from, what, sound } => {
                while voices.try_join_next().is_some() {}
                let comes = inside.mix.add((what == What::Voice).then(|| from.clone()));
                voices.spawn(hear(from, what, sound, comes, inside.clone()));
            }
            Event::Reconnecting => stage = Stage::Reconnecting,
            Event::Reconnected => stage = Stage::Connected,
            Event::NotEncrypted { .. } => return Told::Unencrypted,
            Event::Over(_) => return Told::Out,
            // Pictures only come once they're asked for.
            Event::Joined | Event::Left | Event::Changed | Event::Pictures { .. } => {}
        }
    }
}

/// One of the others.
async fn hear(from: String, what: What, mut sound: Sound, mut comes: Comes, inside: Arc<Inside>) {
    let (mut speaking, mut was_speaking) = (Speaking::default(), false);
    while let Some(frame) = sound.next().await {
        comes.play(&frame);
        if what == What::Voice {
            let samples: Vec<f32> = frame.iter().map(|it| f32::from(*it) / 32768.).collect();
            let is_speaking = speaking.hears(&samples);
            if is_speaking != std::mem::replace(&mut was_speaking, is_speaking) {
                inside.speaks(&from, is_speaking);
            }
        }
    }
    if was_speaking {
        inside.speaks(&from, false);
    }
}

struct Playing {
    chosen: Option<String>,
    /// Fails when they have.
    stopped: oneshot::Receiver<()>,
    _speakers: Box<dyn Send>,
}

/// Plays them all, through the chosen speakers.
async fn play(inside: &Arc<Inside>) -> Infallible {
    let mut wishes = inside.wishes.clone();
    let mut playing: Option<Playing> = None;
    loop {
        let Wishes { choice, muting, volumes, .. } = wishes.borrow_and_update().clone();
        inside.mix.set_volumes(volumes);
        let loudness = if muting.is_deafened() { 0. } else { choice.output_volume() };
        inside.mix.set_loudness(loudness);
        if playing.as_ref().is_none_or(|it| it.chosen != choice.speakers) {
            let before = playing.take();
            let (ways, inside) = (inside.ways.clone(), inside.clone());
            let chosen = choice.speakers.clone();
            let opening = spawn_blocking(move || {
                drop(before);
                // Dropped with what fills them, when they stop.
                let (plays, stopped) = oneshot::channel();
                let mut was = 0.;
                let fill = Box::new(move |samples: &mut [[f32; 2]]| {
                    let _plays = &plays;
                    inside.mix.fill(samples, &mut was);
                });
                let speakers = ways.speakers(chosen.as_deref(), fill).ok()?;
                Some(Playing { chosen, stopped, _speakers: speakers })
            });
            playing = opening.await.ok().flatten();
        }
        let is_playing = playing.is_some();
        let stopped = async {
            match &mut playing {
                Some(it) => drop((&mut it.stopped).await),
                None => sleep(SPEAKERS_AGAIN).await,
            }
        };
        let has_stopped = tokio::select! {
            changed = wishes.changed() => match changed {
                Ok(()) => false,
                // Whoever's wishes these are has gone, and the call goes with them.
                Err(_) => std::future::pending().await,
            },
            () = stopped => is_playing,
        };
        if has_stopped {
            playing = None;
        }
    }
}
