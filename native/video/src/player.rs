//! Playing a video or a sound: decoding a little ahead on a thread of its own, with the sound's clock
//! deciding which picture is shown.
//!
//! The speakers and the window are whoever uses it: it's given a way to open the speakers, and says when
//! there's something new to look at.

use std::collections::VecDeque;
use std::io::{self, Read, Seek};
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::stretch::Stretch;
use crate::{About, Error, Picture, RATE, Size, Sound, Stopper, Video};

/// Seconds of sound decoded ahead, and how many it starts with.
const SOUND_AHEAD: f64 = 0.5;
const SOUND_FIRST: f64 = 0.1;
/// Pictures decoded ahead: each can be tens of MB.
const PICTURES_AHEAD: usize = 3;
/// Without sound to go by, how long a picture stays before it's waiting for the next, in seconds.
const NEXT_WITHIN: f64 = 0.2;
/// Further off than this, in seconds, the clock is put right at once; nearer, little by little, as the
/// speakers don't ask for sound exactly on time.
const FAR_OFF: f64 = 0.1;
/// How long speakers stay open while it's paused: opening them takes a moment.
const SPEAKERS_KEPT: Duration = Duration::from_secs(10);
/// How often to look for speakers again when there are none.
const SPEAKERS_AGAIN: Duration = Duration::from_secs(2);

/// Fills what the speakers play next (left and right), given how long from now it's heard. Dropped when they
/// stop.
pub type Fill = Box<dyn FnMut(&mut [[f32; 2]], Duration) + Send>;
/// Opens the speakers, open until what it gives is dropped. None if there are none.
pub type Speakers = Box<dyn Fn(Fill) -> Option<Box<dyn Send>> + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// Not a video or sound that can be played.
    Unreadable,
    /// It couldn't be downloaded, or decoding it stopped: playing it again tries again.
    Stopped,
}

/// How it's going, for the controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Status {
    /// None until it's open.
    pub about: Option<About>,
    pub at: Duration,
    /// It's to play: perhaps it's still waiting.
    pub playing: bool,
    /// For the download, or to be decoded.
    pub waiting: bool,
    pub ended: bool,
    pub failed: Option<Failed>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Heard {
    /// The speakers aren't open yet.
    NotYet,
    Now,
    /// There are no speakers: the clock goes on without them.
    Never,
}

struct State {
    // What's asked for.
    playing: bool,
    seek: Option<Duration>,
    fit: Option<Size>,
    /// `fit` or its picture isn't the decoder's yet.
    fit_changed: bool,
    volume: f32,
    /// Times as fast as it is.
    speed: f64,
    closed: bool,

    about: Option<About>,
    failed: Option<Failed>,
    ended: bool,

    /// The time it was at `since`, in seconds. It only moves while `running`.
    at: f64,
    since: Instant,
    running: bool,

    sound: VecDeque<[f32; 2]>,
    /// When the first of those is.
    sound_at: f64,
    stretch: Stretch,
    /// All of it's been decoded.
    sound_done: bool,
    heard: Heard,
    /// The speakers haven't had any since it began to run: they put the clock right at once.
    first_sound: bool,

    pictures: VecDeque<Picture>,
    pictures_done: bool,
    /// The last that was decoded, and its size.
    last_picture: f64,
    made: Option<Size>,
    /// The first since it was opened or sought is shown whatever the time, so also while it's paused.
    first_picture: bool,
}

fn seconds(samples: usize) -> f64 {
    samples as f64 / f64::from(RATE)
}

impl State {
    fn new() -> Self {
        Self {
            playing: false,
            seek: None,
            fit: None,
            fit_changed: false,
            volume: 1.,
            speed: 1.,
            closed: false,
            about: None,
            failed: None,
            ended: false,
            at: 0.,
            since: Instant::now(),
            running: false,
            sound: VecDeque::new(),
            sound_at: 0.,
            stretch: Stretch::default(),
            sound_done: false,
            heard: Heard::NotYet,
            first_sound: true,
            pictures: VecDeque::new(),
            pictures_done: false,
            last_picture: 0.,
            made: None,
            first_picture: true,
        }
    }

    fn has_picture(&self) -> bool {
        self.about.is_some_and(|about| about.picture.is_some())
    }

    fn time(&self, now: Instant) -> f64 {
        if !self.running {
            return self.at;
        }
        let time = self.at + now.saturating_duration_since(self.since).as_secs_f64() * self.speed;
        // Sound that runs out stops the clock (`fill`). Without any, it waits for the pictures.
        let silent = self.is_silent() || self.heard != Heard::Now;
        if silent && self.has_picture() && !self.pictures_done {
            time.min(self.last_picture + NEXT_WITHIN).max(self.at)
        } else {
            time
        }
    }

    fn set_time(&mut self, at: f64, now: Instant) {
        self.at = at;
        self.since = now;
    }

    fn stop(&mut self, now: Instant) {
        self.at = self.time(now);
        self.running = false;
    }

    /// There's no more sound.
    fn is_silent(&self) -> bool {
        self.sound_done && self.sound.is_empty() && self.stretch.made() == 0
    }

    fn drop_sound(&mut self, count: usize) {
        if self.stretch.is_on() {
            self.stretch.skip(count as f64);
            self.drop_stretched();
            return;
        }
        let count = count.min(self.sound.len());
        self.sound.drain(..count);
        self.sound_at += seconds(count);
    }

    fn drop_stretched(&mut self) {
        // All of it once nothing more is made of it.
        let is_over = self.sound_done && self.stretch.is_past(self.sound.len());
        let done = self.stretch.done(self.sound.len());
        let done = if is_over { self.sound.len() } else { done };
        self.sound.drain(..done);
        self.sound_at += seconds(done);
    }

    /// When what the speakers get next is.
    fn next_sound(&self) -> f64 {
        if self.sound.is_empty() {
            return self.sound_at - seconds(self.stretch.made()) * self.speed;
        }
        self.sound_at + self.stretch.next(self.speed) / f64::from(RATE)
    }

    /// As much of `into` as there is sound for.
    fn play_into(&mut self, into: &mut [[f32; 2]]) -> usize {
        if self.speed == 1. && !self.stretch.is_on() {
            let count = into.len().min(self.sound.len());
            for (into, sample) in into.iter_mut().zip(self.sound.drain(..count)) {
                *into = sample;
            }
            self.sound_at += seconds(count);
            return count;
        }
        for (count, into) in into.iter_mut().enumerate() {
            if self.stretch.made() == 0 {
                let sound = self.sound.make_contiguous();
                if !self.stretch.step(sound, self.speed, self.sound_done) {
                    return count;
                }
                self.drop_stretched();
            }
            *into = self.stretch.take().unwrap_or_default();
        }
        into.len()
    }

    /// What the speakers play next, heard after `delay` seconds.
    fn fill(&mut self, into: &mut [[f32; 2]], delay: f64, now: Instant) {
        if !self.running || self.sound.is_empty() && self.stretch.made() == 0 {
            return;
        }
        // In the file's time.
        let delay = delay * self.speed;
        if self.first_sound {
            self.first_sound = false;
            self.set_time(self.next_sound() - delay, now);
        }
        let mut off = self.next_sound() - delay - self.time(now);
        // The speakers were away for a while.
        if off < -FAR_OFF {
            self.drop_sound((-off * f64::from(RATE)) as usize);
            off = self.next_sound() - delay - self.time(now);
        }
        let count = self.play_into(into);
        for sample in into.iter_mut().take(count) {
            *sample = sample.map(|side| side * self.volume);
        }
        if count > 0 {
            let time = self.time(now);
            self.set_time(time + if off.abs() > FAR_OFF { off } else { off / 10. }, now);
        }
        let is_out = count < into.len() || self.sound.is_empty() && self.stretch.made() == 0;
        if is_out && !self.sound_done {
            self.stop(now);
        }
    }

    /// Starts the clock once there's enough to go on.
    fn run_if_ready(&mut self, now: Instant) {
        let heard = self.is_silent()
            || self.heard != Heard::NotYet
                && (self.sound_done || seconds(self.sound.len()) >= SOUND_FIRST);
        let seen = !self.first_picture || self.pictures_done || !self.pictures.is_empty();
        if self.playing && !self.running && self.seek.is_none() && heard && seen {
            self.running = true;
            self.first_sound = true;
            self.since = now;
        }
    }

    /// Sound nobody heard.
    fn drop_unheard(&mut self, now: Instant) {
        if self.running && self.heard != Heard::Now {
            let late = (self.time(now) - self.next_sound()) * f64::from(RATE);
            self.drop_sound(late.max(0.) as usize);
        }
    }

    fn add_sound(&mut self, sound: Option<Sound>) {
        /// More is a mistake in the file, not something to keep silent for.
        const MOST: f64 = 30.;
        let Some(Sound { at, samples }) = sound else {
            self.sound_done = true;
            return;
        };
        let missing = at.as_secs_f64() - self.sound_at - seconds(self.sound.len());
        if missing > 0.01 {
            let silence = (missing.min(MOST) * f64::from(RATE)) as usize;
            self.sound.extend(std::iter::repeat_n([0.; 2], silence));
        }
        self.sound.extend(samples);
    }

    /// Pictures nobody looked at in time, to be dropped once the lock's given back.
    fn late(&mut self, now: Instant) -> Vec<Picture> {
        let time = self.time(now);
        let next = self.pictures.iter().skip(1);
        let late = next.take_while(|picture| picture.at.as_secs_f64() <= time).count();
        self.pictures.drain(..late).collect()
    }

    fn is_over(&self, now: Instant) -> bool {
        let time = self.time(now);
        let heard = self.is_silent() && time >= self.sound_at;
        let seen = !self.has_picture()
            || self.pictures_done && self.pictures.is_empty() && time >= self.last_picture;
        self.running && heard && seen
    }

    /// Everything from the place it's at has to be decoded again.
    fn go(&mut self, to: f64, now: Instant) -> VecDeque<Picture> {
        self.running = false;
        self.ended = false;
        self.set_time(to, now);
        self.sound.clear();
        self.stretch = Stretch::default();
        self.sound_at = to;
        self.sound_done = !self.about.is_some_and(|about| about.sound);
        self.pictures_done = !self.has_picture();
        self.last_picture = to;
        self.first_picture = true;
        mem::take(&mut self.pictures)
    }
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    changed: Box<dyn Fn() + Send + Sync>,
    stopper: Mutex<Option<Stopper>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Player(Arc<Shared>);

/// What the thread does next.
enum Work {
    Close,
    Open,
    Seek(Duration),
    Fit(Size),
    Sound,
    Picture(Duration),
    OpenSpeakers,
    CloseSpeakers,
    Wait(Option<Duration>),
}

impl Player {
    /// Paused at the start, with the first picture on its way.
    ///
    /// `open` opens the file, with the graphics card if it's told so; again if it's to be tried again.
    /// `changed` is called, from any thread, when there's a new status, or a picture to look at while it isn't running.
    pub fn new<File: Read + Seek + Send + 'static>(
        open: impl FnMut(bool) -> Result<Video<File>, Error> + Send + 'static,
        speakers: Speakers,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new()),
            wake: Condvar::new(),
            changed: Box::new(changed),
            stopper: Mutex::new(None),
        });
        let thread = Thread {
            shared: shared.clone(),
            open: Box::new(open),
            graphics_card: true,
            video: None,
            speakers,
            open_speakers: None,
            lost: Arc::default(),
            speakers_next: Instant::now(),
            paused: None,
        };
        thread::Builder::new().name("video".into()).spawn(move || thread.run())?;
        Ok(Self(shared))
    }

    fn change(&self, change: impl FnOnce(&mut State, Instant)) {
        change(&mut locked(&self.0.state), Instant::now());
        self.0.wake.notify_one();
    }

    /// After its end, from the start; after an error, it tries again.
    pub fn play(&self) {
        self.change(|state, now| {
            state.playing = true;
            state.failed = state.failed.filter(|failed| *failed == Failed::Unreadable);
            if state.ended {
                state.seek = Some(Duration::ZERO);
                drop(state.go(0., now));
            }
            state.run_if_ready(now);
        });
    }

    pub fn pause(&self) {
        self.change(|state, now| {
            state.playing = false;
            state.stop(now);
        });
    }

    /// Goes on from there if it's playing, or else shows the picture there.
    pub fn seek(&self, to: Duration) {
        self.change(|state, now| {
            let length = state.about.and_then(|about| about.length);
            let to = length.map_or(to, |length| to.min(length));
            state.seek = Some(to);
            drop(state.go(to.as_secs_f64(), now));
        });
    }

    /// Pictures are made at most this big, in the screen's own pixels.
    pub fn fit(&self, most: Size) {
        self.change(|state, _| {
            if state.fit != Some(most) {
                state.fit = Some(most);
                state.fit_changed = true;
            }
        });
    }

    /// 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.change(|state, _| state.volume = volume.clamp(0., 1.));
    }

    /// Times as fast as it is, at the same pitch: 0.25 to 4.
    pub fn set_speed(&self, speed: f64) {
        self.change(|state, now| {
            let time = state.time(now);
            state.set_time(time, now);
            state.speed = speed.clamp(0.25, 4.);
        });
    }

    pub fn status(&self) -> Status {
        let now = Instant::now();
        let state = locked(&self.0.state);
        let at = Duration::from_secs_f64(state.time(now).max(0.));
        Status {
            about: state.about,
            at: state.about.and_then(|about| about.length).map_or(at, |length| at.min(length)),
            playing: state.playing,
            waiting: state.playing && !state.running && state.failed.is_none(),
            ended: state.ended,
            failed: state.failed,
        }
    }

    /// The picture to be shown at this moment, if it isn't the one that's shown already.
    pub fn picture(&self, now: Instant) -> Option<Picture> {
        let mut state = locked(&self.0.state);
        let late = state.late(now);
        let time = state.time(now);
        let due = |picture: &Picture| picture.at.as_secs_f64() <= time;
        let next =
            state.pictures.front().is_some_and(|picture| state.first_picture || due(picture));
        let picture = if next { state.pictures.pop_front() } else { None };
        if picture.is_some() {
            state.first_picture = false;
            state.run_if_ready(now);
        }
        drop(state);
        self.0.wake.notify_one();
        drop(late);
        picture
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.change(|state, _| state.closed = true);
        // It may be waiting for the decoder.
        if let Some(stopper) = locked(&self.0.stopper).as_ref() {
            stopper.stop();
        }
    }
}

struct Thread<File> {
    shared: Arc<Shared>,
    open: Box<dyn FnMut(bool) -> Result<Video<File>, Error> + Send>,
    graphics_card: bool,
    video: Option<Video<File>>,
    speakers: Speakers,
    open_speakers: Option<Box<dyn Send>>,
    /// They stopped by themselves.
    lost: Arc<AtomicBool>,
    speakers_next: Instant,
    paused: Option<Instant>,
}

/// What `changed` is for.
type Seen = (bool, bool, bool, bool, Option<Failed>);

fn seen(state: &State) -> Seen {
    (state.about.is_some(), state.playing, state.running, state.ended, state.failed)
}

impl<File: Read + Seek> Thread<File> {
    fn run(mut self) {
        let shared = self.shared.clone();
        let mut told = seen(&locked(&shared.state));
        loop {
            let now = Instant::now();
            let mut state = locked(&shared.state);
            let late = state.late(now);
            let work = self.next(&mut state, now);
            let news = seen(&state);
            if let Work::Wait(time) = work
                && news == told
            {
                let time = time.unwrap_or(Duration::from_secs(3600)).max(Duration::from_millis(1));
                let _unused = shared.wake.wait_timeout(state, time);
                continue;
            }
            drop(state);
            drop(late);
            if news != told {
                told = news;
                (shared.changed)();
            }
            match work {
                Work::Close => return,
                Work::Wait(_) => {}
                work => {
                    if let Err(error) = self.work(work) {
                        self.fail(&error);
                    }
                }
            }
        }
    }

    fn next(&mut self, state: &mut State, now: Instant) -> Work {
        if state.closed {
            return Work::Close;
        }
        if self.lost.swap(false, Ordering::AcqRel) {
            self.open_speakers = None;
            self.speakers_next = now;
            state.heard = Heard::Never;
        }
        let mut wait = Vec::new();
        if state.playing {
            self.paused = None;
        } else if self.open_speakers.is_some() {
            let paused = now - *self.paused.get_or_insert(now);
            if paused >= SPEAKERS_KEPT {
                state.heard = Heard::NotYet;
                return Work::CloseSpeakers;
            }
            wait.push((SPEAKERS_KEPT - paused).as_secs_f64());
        }
        if state.failed.is_some() {
            return Work::Wait(wait.pop().map(Duration::from_secs_f64));
        }
        if self.video.is_none() {
            return Work::Open;
        }
        if let Some(to) = state.seek.take() {
            return Work::Seek(to);
        }
        if let Some(fit) = state.fit.filter(|_| mem::take(&mut state.fit_changed)) {
            return Work::Fit(fit);
        }
        let sound = state.about.is_some_and(|about| about.sound);
        if sound && state.playing && self.open_speakers.is_none() {
            if now >= self.speakers_next {
                return Work::OpenSpeakers;
            }
            wait.push((self.speakers_next - now).as_secs_f64());
        }
        state.drop_unheard(now);
        state.run_if_ready(now);
        if !state.sound_done && seconds(state.sound.len()) < SOUND_AHEAD * state.speed.max(1.) {
            return Work::Sound;
        }
        let time = state.time(now);
        if !state.pictures_done && state.pictures.len() < PICTURES_AHEAD {
            let from = if state.running { time.max(0.) } else { 0. };
            return Work::Picture(Duration::from_secs_f64(from));
        }
        if state.is_over(now) {
            state.at = time;
            state.playing = false;
            state.running = false;
            state.ended = true;
        }
        if state.running {
            if !state.sound_done {
                let ahead = SOUND_AHEAD / 2. * state.speed.max(1.);
                wait.push((seconds(state.sound.len()) - ahead) / state.speed);
            }
            // Dropping one that nobody looked at, when the next is due.
            wait.extend(
                state.pictures.get(1).map(|next| (next.at.as_secs_f64() - time) / state.speed),
            );
            if state.sound_done && state.pictures_done {
                wait.push((state.sound_at.max(state.last_picture) - time) / state.speed);
            }
        }
        let soonest = wait.into_iter().min_by(f64::total_cmp);
        Work::Wait(soonest.map(|time| Duration::from_secs_f64(time.max(0.))))
    }

    fn work(&mut self, work: Work) -> Result<(), Error> {
        let shared = self.shared.clone();
        let state = || locked(&shared.state);
        match work {
            Work::Open => {
                let video = (self.open)(self.graphics_card)?;
                *locked(&shared.stopper) = Some(video.stopper());
                let mut state = state();
                state.about = Some(*video.about());
                // Where it was, when it's opened again.
                let to = state.seek.unwrap_or(Duration::from_secs_f64(state.at));
                state.seek = (to > Duration::ZERO).then_some(to);
                drop(state.go(to.as_secs_f64(), Instant::now()));
                state.fit_changed = state.fit.is_some();
                self.video = Some(video);
            }
            Work::OpenSpeakers => self.open_speakers(),
            Work::CloseSpeakers => {
                self.open_speakers = None;
                self.lost = Arc::default();
            }
            work => {
                let Some(video) = &mut self.video else { return Ok(()) };
                match work {
                    Work::Seek(to) => video.seek(to)?,
                    Work::Fit(most) => {
                        video.fit(most)?;
                        let mut state = state();
                        let wanted = video.about().picture.map(|size| size.within(most));
                        // Playing, the next is soon enough.
                        if !state.playing && state.made.is_some() && state.made != wanted {
                            let at = state.at;
                            state.seek.get_or_insert(Duration::from_secs_f64(at));
                            let ended = state.ended;
                            drop(state.go(at, Instant::now()));
                            state.ended = ended;
                        }
                    }
                    Work::Sound => {
                        let sound = video.sound()?;
                        let mut state = state();
                        if state.seek.is_none() {
                            state.add_sound(sound);
                        }
                    }
                    Work::Picture(from) => {
                        let picture = video.picture(from)?;
                        let mut state = state();
                        if state.seek.is_some() {
                            return Ok(());
                        }
                        let first = state.first_picture && state.pictures.is_empty();
                        match picture {
                            Some(picture) => {
                                // From where it waited for this one, if it did.
                                let now = Instant::now();
                                let time = state.time(now);
                                state.set_time(time, now);
                                state.last_picture = picture.at.as_secs_f64();
                                state.made = Some(picture.size);
                                state.pictures.push_back(picture);
                            }
                            None => state.pictures_done = true,
                        }
                        drop(state);
                        if first {
                            (shared.changed)();
                        }
                    }
                    Work::Close
                    | Work::Open
                    | Work::OpenSpeakers
                    | Work::CloseSpeakers
                    | Work::Wait(_) => {}
                }
            }
        }
        Ok(())
    }

    fn open_speakers(&mut self) {
        let shared = Arc::downgrade(&self.shared);
        // One of its own: those before can still be on their way out.
        self.lost = Arc::default();
        let lost = Lost(self.lost.clone());
        let opened = (self.speakers)(Box::new(move |into, delay| {
            let _lost = &lost;
            if let Some(shared) = shared.upgrade() {
                locked(&shared.state).fill(into, delay.as_secs_f64(), Instant::now());
            }
        }));
        let there = opened.is_some();
        self.open_speakers = opened;
        if !there {
            self.lost = Arc::default();
            self.speakers_next = Instant::now() + SPEAKERS_AGAIN;
        }
        locked(&self.shared.state).heard = if there { Heard::Now } else { Heard::Never };
    }

    fn fail(&mut self, error: &Error) {
        self.video = None;
        let mut state = locked(&self.shared.state);
        // Some drivers break: once more, without the graphics card.
        if matches!(error, Error::Stopped(_)) && mem::take(&mut self.graphics_card) {
            state.stop(Instant::now());
            return;
        }
        state.stop(Instant::now());
        state.playing = false;
        state.failed = Some(match error {
            Error::Unreadable => Failed::Unreadable,
            Error::File(_) | Error::Stopped(_) => Failed::Stopped,
        });
    }
}

/// Says so when what holds it is dropped.
struct Lost(Arc<AtomicBool>);

impl Drop for Lost {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
