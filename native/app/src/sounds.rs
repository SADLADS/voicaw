//! Plays the app's own sounds, through the speakers that are chosen for calls (`client/src/sounds/sounds.js`). A call's
//! microphone doesn't hear them, as it's told of all that's played. Soundboards' are played with them.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use gpui::{App, Global};
use tokio::sync::oneshot;
use voicaw_client::sounds::{RATE, Sound};

use crate::calling::ways::Ways;
use crate::look::Looks;
use crate::video::Heard;

/// Left and right, [`RATE`] a second.
pub type Clip = Arc<[[f32; 2]]>;

/// The same one isn't played again before that: two people may leave at once.
const GAP: Duration = Duration::from_millis(100);
/// How often it's looked whether the speakers are still there, and still needed.
const LOOKS: Duration = Duration::from_millis(500);
/// They stay open for a while: opening them again takes a moment, and somebody who holds a key to talk hears one after
/// the other.
const STAYS: Duration = Duration::from_secs(5);

struct Ask {
    does: Does,
    /// None: the system's.
    speakers: Option<String>,
}

enum Does {
    Play(Sound, f32),
    /// Again and again, instead of the one that rang before.
    Ring(Option<(Sound, f32)>),
    /// Instead of the one that this person played before.
    Clip(Option<i64>, Option<(Clip, f32)>),
    /// None of what anybody played any more.
    EndClips,
}

struct Sounds {
    asks: Sender<Ask>,
    last: HashMap<Sound, Instant>,
    rings: Option<Sound>,
}

impl Global for Sounds {}

impl Sounds {
    fn start(ways: Arc<dyn Ways>) -> Self {
        let (asks, asked) = channel();
        // Without it there are no sounds.
        let _ = thread::Builder::new().name("sounds".into()).spawn(move || run(&*ways, &asked));
        Self { asks, last: HashMap::new(), rings: None }
    }

    fn of(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            let ways = Arc::new(cx.default_global::<Heard>().clone());
            cx.set_global(Self::start(ways));
        }
        cx.global_mut()
    }

    fn ask(&self, does: Does, speakers: Option<String>) {
        // Fails only without its thread.
        let _ = self.asks.send(Ask { does, speakers });
    }
}

/// Once, if it's wanted.
pub fn play(sound: Sound, cx: &mut App) {
    let settings = cx.settings();
    let Some(loudness) = settings.sounds.loudness(sound) else { return };
    let speakers = settings.voice.speakers.clone();
    let sounds = Sounds::of(cx);
    let now = Instant::now();
    if sounds.last.get(&sound).is_none_or(|last| now - *last >= GAP) {
        sounds.last.insert(sound, now);
        sounds.ask(Does::Play(sound, loudness), speakers);
    }
}

/// This one rings from now on, or none does.
pub fn ring(sound: Option<Sound>, cx: &mut App) {
    if sound.is_none() && !cx.has_global::<Sounds>() {
        return;
    }
    let settings = cx.settings();
    let speakers = settings.voice.speakers.clone();
    let wanted = sound.and_then(|sound| Some((sound, settings.sounds.loudness(sound)?)));
    let sounds = Sounds::of(cx);
    if std::mem::replace(&mut sounds.rings, sound) != sound {
        sounds.ask(Does::Ring(wanted), speakers);
    }
}

/// Instead of what `whose` played before, or with nothing in its place. Nobody's never ends another.
pub fn play_clip(whose: Option<i64>, clip: Option<(Clip, f32)>, cx: &mut App) {
    if clip.is_none() && !cx.has_global::<Sounds>() {
        return;
    }
    let speakers = cx.settings().voice.speakers.clone();
    Sounds::of(cx).ask(Does::Clip(whose, clip), speakers);
}

/// Nobody's is heard any more.
pub fn end_clips(cx: &mut App) {
    if let Some(sounds) = cx.try_global::<Sounds>() {
        sounds.ask(Does::EndClips, cx.settings().voice.speakers.clone());
    }
}

struct Going {
    /// Whose clip it is.
    whose: Option<i64>,
    samples: Clip,
    loudness: f32,
    at: usize,
    /// It begins again after so many samples.
    every: Option<usize>,
}

impl Going {
    fn new(sound: Sound, loudness: f32, rings: bool) -> Self {
        let every = sound.every().filter(|_| rings);
        let every = every.map(|every| (every.as_secs_f32() * RATE) as usize);
        let samples = sound.samples(loudness).into_iter().map(|it| [it; 2]).collect();
        Self { whose: None, samples, loudness: 1., at: 0, every }
    }

    fn add_to(&mut self, out: &mut [[f32; 2]]) {
        for out in out {
            let sample = self.samples.get(self.at).copied().unwrap_or_default();
            let [left, right] = sample.map(|it| it * self.loudness);
            *out = [out[0] + left, out[1] + right];
            self.at += 1;
            if self.every == Some(self.at) {
                self.at = 0;
            }
        }
    }

    fn is_over(&self) -> bool {
        self.every.is_none() && self.at >= self.samples.len()
    }
}

/// What's played just now.
#[derive(Default)]
struct Board {
    once: Vec<Going>,
    ring: Option<Going>,
}

impl Board {
    fn fill(&mut self, out: &mut [[f32; 2]]) {
        out.fill([0.; 2]);
        for going in self.once.iter_mut().chain(&mut self.ring) {
            going.add_to(out);
        }
        self.once.retain(|going| !going.is_over());
        for sample in out {
            *sample = sample.map(|it| it.clamp(-1., 1.));
        }
    }

    fn clip(&mut self, whose: Option<i64>, clip: Option<(Clip, f32)>) {
        if whose.is_some() {
            self.once.retain(|going| going.whose != whose);
        }
        let clip =
            clip.map(|(samples, loudness)| Going { whose, samples, loudness, at: 0, every: None });
        self.once.extend(clip);
    }

    fn is_silent(&self) -> bool {
        self.once.is_empty() && self.ring.is_none()
    }
}

/// The speakers.
struct Open {
    chosen: Option<String>,
    /// Told, or dropped, when they have.
    stopped: oneshot::Receiver<()>,
    _speakers: Box<dyn Send>,
}

fn locked(board: &Mutex<Board>) -> MutexGuard<'_, Board> {
    board.lock().unwrap_or_else(PoisonError::into_inner)
}

/// On a thread of its own, until nobody can ask any more.
fn run(ways: &dyn Ways, asks: &Receiver<Ask>) {
    let board = Arc::new(Mutex::new(Board::default()));
    let mut open: Option<Open> = None;
    let mut chosen = None;
    let mut used = Instant::now();
    loop {
        let is_idle = open.is_none() && locked(&board).is_silent();
        let ask = if is_idle {
            asks.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            asks.recv_timeout(LOOKS)
        };
        match ask {
            Ok(Ask { does, speakers }) => {
                chosen = speakers;
                match does {
                    Does::Play(sound, loudness) => {
                        let going = Going::new(sound, loudness, false);
                        locked(&board).once.push(going);
                    }
                    Does::Ring(sound) => {
                        let ring = sound.map(|(sound, loud)| Going::new(sound, loud, true));
                        // Dropped once the speakers can go on.
                        let _before = std::mem::replace(&mut locked(&board).ring, ring);
                    }
                    Does::Clip(whose, clip) => locked(&board).clip(whose, clip),
                    Does::EndClips => locked(&board).once.retain(|going| going.whose.is_none()),
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let has_stopped = |it: &mut Open| {
            !matches!(it.stopped.try_recv(), Err(oneshot::error::TryRecvError::Empty))
        };
        if open.as_mut().is_some_and(|it| it.chosen != chosen || has_stopped(it)) {
            open = None;
        }
        if locked(&board).is_silent() {
            if used.elapsed() >= STAYS {
                open = None;
            }
            continue;
        }
        used = Instant::now();
        if open.is_none() {
            let (plays, stopped) = oneshot::channel::<()>();
            let filled = board.clone();
            let fill = Box::new(move |samples: &mut [[f32; 2]]| {
                let _plays = &plays;
                locked(&filled).fill(samples);
            });
            open = ways.speakers(chosen.as_deref(), fill).ok().map(|speakers| Open {
                chosen: chosen.clone(),
                stopped,
                _speakers: speakers,
            });
            if open.is_none() {
                // It would be too late once there are some. What rings still does then.
                locked(&board).once.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use futures::future::BoxFuture;
    use voicaw_sound::{Error, Settings, Whose};

    use super::*;
    use crate::calling::ways::{Fill, Hears, OnHeard, OnPicture, OnSeen, OnSound, Sharing, Source};

    /// Speakers that play when they're told to.
    #[derive(Default)]
    struct Pretend(Mutex<Vec<(Option<String>, Fill)>>);

    struct Computer(Arc<Pretend>);

    impl Ways for Computer {
        fn microphone(
            &self,
            _: Option<&str>,
            _: Settings,
            _: OnHeard,
        ) -> Result<Box<dyn Hears>, Error> {
            Err(Error::NoDevice)
        }

        fn speakers(&self, chosen: Option<&str>, fill: Fill) -> Result<Box<dyn Send>, Error> {
            if chosen == Some("gone") {
                return Err(Error::NoDevice);
            }
            self.0.0.lock().unwrap().push((chosen.map(str::to_owned), fill));
            Ok(Box::new(()))
        }

        fn camera(
            &self,
            _: Option<&str>,
            _: OnSeen,
        ) -> Result<Box<dyn Send>, voicaw_camera::Error> {
            Err(voicaw_camera::Error::NoCamera)
        }

        fn screen(
            &self,
            _: Source,
            _: voicaw_screen::Quality,
            _: OnPicture,
            _: crate::calling::ways::OnTrouble,
        ) -> BoxFuture<'static, Sharing> {
            Box::pin(async { Ok(None) })
        }

        fn others(&self, _: Whose, _: OnSound) -> Result<Box<dyn Send>, Error> {
            Err(Error::NoDevice)
        }
    }

    impl Pretend {
        /// The loudest of the next so many seconds from the speakers opened last.
        fn plays(&self, seconds: f32) -> f32 {
            let mut out = vec![[0.; 2]; (seconds * RATE) as usize];
            self.0.lock().unwrap().last_mut().unwrap().1(&mut out);
            out.iter().fold(0., |most, it| it[0].abs().max(most))
        }

        fn wait(&self, count: usize) {
            let end = Instant::now() + Duration::from_secs(10);
            while self.0.lock().unwrap().len() != count {
                assert!(Instant::now() < end, "{count} speakers");
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn somebodys_clip_ends_only_their_own() {
        let mut board = Board::default();
        let clip = |level: f32| Some((Clip::from(vec![[level, 0.]; 100]), 0.5));
        let next = |board: &mut Board| {
            let mut out = [[0.; 2]; 10];
            board.fill(&mut out);
            out[0]
        };
        board.clip(Some(1), clip(0.2));
        board.clip(Some(2), clip(0.4));
        board.clip(None, clip(0.8));
        assert!((next(&mut board)[0] - 0.7).abs() < 1e-6);
        board.clip(Some(1), clip(0.6));
        board.clip(None, clip(0.2));
        let [left, right] = next(&mut board);
        assert!((left - 1.).abs() < 1e-6 && right == 0.);
        board.clip(Some(2), None);
        assert!((next(&mut board)[0] - 0.8).abs() < 1e-6);
        for _ in 0..10 {
            next(&mut board);
        }
        assert!(board.is_silent());
    }

    #[test]
    fn they_are_played_and_ring_until_they_are_not_to() {
        let pretend = Arc::new(Pretend::default());
        let sounds = Sounds::start(Arc::new(Computer(pretend.clone())));
        sounds.ask(Does::Play(Sound::Mute, 1.), None);
        pretend.wait(1);
        assert!(pretend.plays(0.1) > 0.04);
        pretend.plays(0.2);
        assert_eq!(pretend.plays(0.1), 0.);
        // Other speakers, where it rings again after its pause.
        sounds.ask(Does::Ring(Some((Sound::IncomingRing, 0.5))), Some("others".into()));
        pretend.wait(2);
        for _ in 0..3 {
            let ring = pretend.plays(0.9);
            assert!((0.04..0.046).contains(&ring), "{ring}");
            assert_eq!(pretend.plays(2.1), 0.);
        }
        // They're unplugged, and it rings where there are some again.
        pretend.0.lock().unwrap().clear();
        pretend.wait(1);
        assert!(pretend.plays(0.9) > 0.04);
        sounds.ask(Does::Ring(None), Some("others".into()));
        let end = Instant::now() + Duration::from_secs(10);
        while pretend.plays(3.) > 0. {
            assert!(Instant::now() < end, "it still rings");
        }
        // One that can't be heard now isn't later.
        sounds.ask(Does::Play(Sound::Mute, 1.), Some("gone".into()));
        sounds.ask(Does::Play(Sound::UserJoin, 1.), Some("others".into()));
        pretend.wait(2);
        assert!((0.05..0.075).contains(&pretend.plays(0.1)));
    }
}
