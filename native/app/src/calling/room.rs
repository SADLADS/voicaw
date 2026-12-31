//! Being in a call: joining it as `Calls` orders, sending what we say, playing the others, and leaving
//! (`client/src/voice/voiceClient.js`). Without anything of the window, and all of it on a Tokio runtime.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use futures::Stream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinSet, spawn_blocking};
use tokio::time::{Instant, sleep, sleep_until, timeout};
use voicaw_call::{
    Allowed, Call, Camera, Ended, Event, Events, I420Buffer, Person, Size, Sound, Speaking, What,
};
use voicaw_client::calls::{self, Order, Room, Told};
use voicaw_client::muting::Muting;
use voicaw_client::settings::ViewQuality;
use voicaw_client::streaming::Limit;
use voicaw_client::voice::Choice;
use voicaw_screen::Unhooked;

use super::mix::{Comes, Mix, Volumes};
use super::screen::Shared;
use super::sight::Sight;
use super::ways::Ways;
use super::{camera, microphone, screen};

/// The most there is of a camera while data's saved.
const SMALL_CAMERA: (u32, u32) = (640, 360);
/// A voice channel that's still lost after this is joined anew, which may be sooner than LiveKit gives up.
const JOINED_ANEW: Duration = Duration::from_secs(15);
/// How soon it's known that a call is lost once something in it fails.
const KNOWN_LOST: Duration = Duration::from_secs(1);
/// Before looking for speakers again when there are none.
const SPEAKERS_AGAIN: Duration = Duration::from_secs(2);

/// What somebody wants in every call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wishes {
    pub choice: Choice,
    pub muting: Muting,
    pub volumes: Volumes,
    pub quality: ViewQuality,
    /// Whose screen comes, with its sound.
    pub watching: Option<String>,
    /// Whose cameras are seen, and how large in pixels.
    pub cameras: BTreeMap<String, (u32, u32)>,
    /// Our own, while it's to be on.
    pub camera: Option<Wished>,
    /// And our screen.
    pub screen: Option<Shared>,
    /// Of push to talk.
    pub is_key_held: bool,
    /// And the button for it.
    pub is_button_held: bool,
}

/// Something of ours that's to be sent. In no other call than the one it was turned on in, but still when that has
/// to be joined again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wished {
    pub call: String,
    /// How often it's been turned on: if that failed, it's only tried again when somebody asks again.
    pub press: usize,
}

impl Wishes {
    pub(super) fn is_held(&self) -> bool {
        self.is_key_held || self.is_button_held
    }

    /// Whatever was turned on in another call than this one is over, as the same one may be joined again. Whether anything was.
    pub(super) fn is_in(&mut self, call: Option<&str>) -> bool {
        let is_other = |it: &Wished| Some(it.call.as_str()) != call;
        let camera = self.camera.take_if(|it| is_other(it));
        let screen = self.screen.take_if(|it| is_other(&it.wished));
        camera.is_some() || screen.is_some()
    }

    /// All that's to be asked for besides voices.
    fn sights(&self) -> HashMap<(String, What), Size> {
        let saves = self.quality == ViewQuality::Low;
        let screen = self.watching.iter().flat_map(|who| {
            let size = if saves { Size::Least } else { Size::Full };
            [((who.clone(), What::Screen), size), ((who.clone(), What::ScreenSound), Size::Full)]
        });
        let cameras = self.cameras.iter().map(|(who, &(width, height))| {
            let size = match saves {
                true => Size::Fill(width.min(SMALL_CAMERA.0), height.min(SMALL_CAMERA.1)),
                false => Size::Fill(width, height),
            };
            ((who.clone(), What::Camera), size)
        });
        screen.chain(cameras).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Joining,
    Connected,
    /// It's lost, and comes back by itself if it can.
    Reconnecting,
}

/// Why nobody hears or sees us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The system doesn't let us.
    Blocked,
    /// There's none.
    Missing,
    Failed,
}

/// What couldn't be shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unshared {
    Screen,
    /// The screen is.
    Sound,
    /// Its window is, unless it's lost.
    Game(Unhooked),
}

/// The call this device is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Now {
    pub call: String,
    pub stage: Stage,
    /// Who we are in it. Empty before we're there.
    pub me: String,
    /// Another one if it had to be joined anew (`Call::session`).
    pub session: String,
    pub others: Vec<Person>,
    /// What we may send.
    pub allowed: Allowed,
    /// And how much of our screen.
    pub limit: Limit,
    /// The screens and cameras that come, and our own.
    pub sights: Vec<Sight>,
    /// Ourselves too.
    pub speaking: HashSet<String>,
    /// It's sent because somebody holds the key to talk, or has only just let it go.
    pub is_held: bool,
    /// Until there's a microphone that works.
    pub trouble: Option<Trouble>,
    /// How often there was trouble: it may be the same again.
    pub failures: usize,
    /// Our camera's on, and sent.
    pub has_camera: bool,
    /// Which time it couldn't be turned on, and why, until it's tried again.
    pub camera_trouble: Option<(usize, Trouble)>,
    /// Our screen, or a window of it, is shared.
    pub has_screen: bool,
    /// Which time it, or its sound, couldn't be shared, until it's tried again.
    pub screen_trouble: Option<(usize, Unshared)>,
}

impl Now {
    /// How somebody's camera is, or our own.
    pub fn camera_of(&self, who: &str) -> Camera {
        if who == self.me {
            return if self.has_camera { Camera::On } else { Camera::Off };
        }
        self.others.iter().find(|one| one.id == who).map_or(Camera::Off, |one| one.camera)
    }

    /// Somebody's screen is there to be watched, or our own.
    pub fn shares(&self, who: &str) -> bool {
        match who == self.me {
            true => self.has_screen,
            false => self.others.iter().any(|one| one.id == who && one.shares_screen),
        }
    }

    /// Whose are seen, ourselves first.
    pub fn cameras(&self) -> impl Iterator<Item = &str> {
        let all = [&self.me].into_iter().chain(self.others.iter().map(|one| &one.id));
        all.map(String::as_str).filter(|who| self.camera_of(who) == Camera::On)
    }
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

    /// Whether we've just lost the call. It's there again after that.
    pub(super) async fn was_lost(&self) -> bool {
        let mut now = self.now.subscribe();
        let is_at =
            |stage| move |now: &Option<Now>| now.as_ref().is_some_and(|now| now.stage == stage);
        // What fails may be known before that it's lost.
        let is_lost = timeout(KNOWN_LOST, now.wait_for(is_at(Stage::Reconnecting))).await.is_ok();
        // Fails when nobody's in anything any more, and this ends with that.
        is_lost && now.wait_for(is_at(Stage::Connected)).await.is_ok()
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
                let next = be_in(&room, &inside, &mut orders, &tell).await;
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
    tell: &UnboundedSender<(String, Told)>,
) -> Result<Option<Order>, Told> {
    inside.now.send_replace(Some(Now {
        call: room.call.clone(),
        stage: Stage::Joining,
        me: String::new(),
        session: String::new(),
        others: Vec::new(),
        allowed: Allowed::default(),
        limit: room.limit,
        sights: Vec::new(),
        speaking: HashSet::new(),
        is_held: false,
        trouble: None,
        failures: 0,
        has_camera: false,
        camera_trouble: None,
        has_screen: false,
        screen_trouble: None,
    }));
    let (address, token, key) = (room.address.clone(), room.token.clone(), room.key.clone());
    let mut joining =
        tokio::spawn(async move { Call::join(&address, &token, key.as_deref()).await.ok() });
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
    // Nobody's there to be told once they've logged out.
    let _ = tell.send((room.call.clone(), Told::Entered));
    let allowed = watch::Sender::new(call.allowed());
    let joined_anew = room.key.is_none().then_some(JOINED_ANEW);
    let over = tokio::select! {
        biased;
        next = orders.recv() => Ok(next),
        end = follow(&call, &mut events, inside, &allowed, joined_anew) => Err(end),
        never = microphone::speak(&call, inside, allowed.subscribe(), room.bits.clone()) => match never {},
        never = camera::film(&call, &room.call, inside, allowed.subscribe()) => match never {},
        never = screen::share(&call, (&room.call, room.limit), inside, allowed.subscribe()) => match never {},
        never = play(inside) => match never {},
        never = look(&call, inside) => match never {},
    };
    // It tells the server, which may not answer. What's next needn't wait for that.
    tokio::spawn(call.leave());
    over
}

/// Takes what happens in it as it comes, until it's over by itself. `joined_anew`: how long it may be lost before.
async fn follow(
    call: &Call,
    events: &mut Events,
    inside: &Arc<Inside>,
    allowed: &watch::Sender<Allowed>,
    joined_anew: Option<Duration>,
) -> Told {
    // They end with this.
    let mut voices = JoinSet::new();
    let mut stage = Stage::Connected;
    let mut lost_at: Option<Instant> = None;
    loop {
        // While it's lost nobody seems to be there.
        if stage == Stage::Connected {
            let (others, session) = (call.others(), call.session());
            let (may, me) = (call.allowed(), call.own_id());
            inside.change(|now| {
                now.me = me;
                (now.stage, now.others, now.session, now.allowed) = (stage, others, session, may);
            });
            allowed.send_if_modified(|now| std::mem::replace(now, may) != may);
        } else {
            inside.change(|now| now.stage = stage);
        }
        let until = lost_at.and_then(|at| at.checked_add(joined_anew?));
        let event = tokio::select! {
            event = events.next() => event,
            () = sleep_until(until.unwrap_or_else(Instant::now)), if until.is_some() => {
                return Told::Out(calls::Ended::Lost);
            }
        };
        match event {
            Event::Sound { from, what, sound } => {
                while voices.try_join_next().is_some() {}
                let comes = inside.mix.add((from.clone(), what));
                voices.spawn(hear(from, what, sound, comes, inside.clone()));
            }
            Event::Reconnecting => {
                stage = Stage::Reconnecting;
                lost_at.get_or_insert_with(Instant::now);
            }
            Event::Reconnected => (stage, lost_at) = (Stage::Connected, None),
            Event::NotEncrypted { .. } => return Told::Unencrypted,
            Event::Over(end) => return Told::Out(why(end)),
            Event::Pictures { from, what, pictures } => {
                let sight = Sight::new(from, what);
                voices.spawn(see(sight, pictures.stream(), inside.clone()));
            }
            Event::Joined | Event::Left | Event::Changed => {}
        }
    }
}

fn why(end: Ended) -> calls::Ended {
    match end {
        Ended::Elsewhere => calls::Ended::Elsewhere,
        Ended::Removed => calls::Ended::Removed,
        // We only leave when nobody waits for this any more.
        Ended::Closed | Ended::Left => calls::Ended::Closed,
        Ended::Lost => calls::Ended::Lost,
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

/// Somebody's camera or screen, or our own.
pub(super) async fn see(
    sight: Sight,
    pictures: impl Stream<Item = I420Buffer> + Unpin,
    inside: Arc<Inside>,
) {
    inside.change(|now| now.sights.push(sight.clone()));
    sight.follow(pictures).await;
    inside.change(|now| now.sights.retain(|one| *one != sight));
}

/// Asks for what's to be seen, and not for anything else.
async fn look(call: &Call, inside: &Arc<Inside>) -> Infallible {
    let mut wishes = inside.wishes.clone();
    let mut asked: HashMap<(String, What), Size> = HashMap::new();
    loop {
        let wanted = wishes.borrow_and_update().sights();
        for (who, what) in asked.keys().filter(|it| !wanted.contains_key(it)) {
            call.watch(who, *what, None);
        }
        for (it, size) in wanted.iter().filter(|(it, size)| asked.get(it) != Some(size)) {
            call.watch(&it.0, it.1, Some(*size));
        }
        asked = wanted;
        if wishes.changed().await.is_err() {
            // Whoever's wishes these are has gone, and the call goes with them.
            std::future::pending::<()>().await;
        }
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
