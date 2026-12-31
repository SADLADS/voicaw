//! Being in a call as the app is, with a microphone, speakers and cameras that aren't there, on a LiveKit server of the test's
//! own.
#![allow(clippy::unwrap_used)]

#[path = "../../call/tests/server/mod.rs"]
#[allow(dead_code, reason = "voicaw-call's own tests use the rest")]
mod server;

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::json;
use server::{SOON, Server};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};
use voicaw_app::calling::room::{Now, Stage, Trouble, Unshared, Wished, Wishes, run};
use voicaw_app::calling::screen::Shared;
use voicaw_app::calling::ways::{
    Fill, Hears, OnHeard, OnPicture, OnSeen, OnSound, OnTrouble, Sharing, Source, Ways,
};
use voicaw_call::{
    Call, Camera, Event, Events, FRAME, RATE, Showing, Shown, Size, Space, VideoBuffer, Voice, What,
};
use voicaw_camera::{Picture, Seen};
use voicaw_client::calls::{BITS_PER_SECOND, Ended, Order, Room, Told};
use voicaw_client::settings::ViewQuality;
use voicaw_client::streaming::{Limit, Quality, Rate};
use voicaw_client::voice::Choice;
use voicaw_screen::{Id, Unhooked};
use voicaw_sound::{Chain, Error, Heard, Settings, Whose};

const KEY: [u8; 32] = [3; 32];
/// What our microphone hears, and what the other one says.
const OURS: f32 = 440.;
const THEIRS: f32 = 1000.;
/// What another program here plays.
const PROGRAMS: f32 = 700.;
/// The two halves of what our camera sees.
const BRIGHT: u8 = 200;
const DARK: u8 = 50;

/// 10 ms of a tone, the `at`th of them.
fn tone(hertz: f32, at: usize) -> [f32; FRAME] {
    std::array::from_fn(|sample| {
        // Whole turns every 10 ms.
        let turns = (at * FRAME + sample) as f32 * hertz / RATE as f32;
        0.3 * (turns.fract() * TAU).sin()
    })
}

/// How loud a tone is in what's heard: 0.3 as it's sent.
fn loud(hertz: f32, samples: &[f32]) -> f32 {
    let (mut across, mut up) = (0., 0.);
    for (at, sample) in samples.iter().enumerate() {
        let turn = at as f32 * hertz / RATE as f32 * TAU;
        across += sample * turn.cos();
        up += sample * turn.sin();
    }
    2. * f32::hypot(across, up) / samples.len().max(1) as f32
}

/// The computer's sound.
#[derive(Default)]
struct Pretend {
    /// Why there's no microphone.
    refuses: Mutex<Option<Error>>,
    /// Those that were turned on.
    microphones: Mutex<Vec<(Option<String>, Weak<Microphone>)>>,
    /// The last one's gone.
    is_lost: AtomicBool,
    speakers: Mutex<Vec<Option<String>>>,
    /// They're unplugged.
    stops: AtomicBool,
    played: Arc<Mutex<Vec<f32>>>,
    /// Why there's no camera.
    refuses_camera: Mutex<Option<voicaw_camera::Error>>,
    cameras: Mutex<Vec<(Option<String>, Weak<()>)>>,
    /// It's unplugged.
    camera_is_lost: AtomicBool,
    /// What the person says when the desktop asks what to share, or None while they don't say.
    #[cfg(target_os = "linux")]
    says: Mutex<Option<bool>>,
    /// Somebody's still being asked.
    #[cfg(target_os = "linux")]
    asks: Mutex<Weak<()>>,
    screens: Mutex<Vec<(Source, voicaw_screen::Quality, Weak<()>)>>,
    /// The window's closed.
    screen_is_gone: AtomicBool,
    /// Other programs' sound can't be had.
    refuses_others: AtomicBool,
    /// What's told if a game is shared.
    game: Mutex<Option<OnTrouble>>,
    /// Whether it's heard.
    others: Mutex<Weak<()>>,
}

/// A window that can't be shared.
const GONE: Source = Source::This(Id::Window(404));
/// One that can.
const WINDOW: Source = Source::This(Id::Window(7));

struct Microphone(Mutex<Option<Settings>>);

struct Holds(Arc<Microphone>);

impl Hears for Holds {
    fn set(&self, settings: Settings) {
        *self.0.0.lock().unwrap() = Some(settings);
    }
}

struct Computer(Arc<Pretend>);

impl Ways for Computer {
    fn microphone(
        &self,
        chosen: Option<&str>,
        settings: Settings,
        mut on_heard: OnHeard,
    ) -> Result<Box<dyn Hears>, Error> {
        if let Some(why) = self.0.refuses.lock().unwrap().take() {
            return Err(why);
        }
        let ours = Arc::new(Microphone(Mutex::default()));
        let (there, pretend) = (Arc::downgrade(&ours), self.0.clone());
        pretend.is_lost.store(false, Ordering::Relaxed);
        let chosen = chosen.map(str::to_owned);
        self.0.microphones.lock().unwrap().push((chosen, there.clone()));
        std::thread::spawn(move || {
            let mut chain = Chain::new(settings);
            let mut every = Every::default();
            while let Some(now) = there.upgrade() {
                if pretend.is_lost.swap(false, Ordering::Relaxed) {
                    return on_heard(Heard::Lost);
                }
                if let Some(settings) = now.0.lock().unwrap().take() {
                    chain.set(settings);
                }
                drop(now);
                let mut frame = tone(OURS, every.next());
                let level = chain.process(&mut frame);
                on_heard(Heard::Frame(&frame, level));
            }
        });
        Ok(Box::new(Holds(ours)))
    }

    fn speakers(&self, chosen: Option<&str>, mut fill: Fill) -> Result<Box<dyn Send>, Error> {
        self.0.speakers.lock().unwrap().push(chosen.map(str::to_owned));
        let ours = Arc::new(());
        let (there, pretend) = (Arc::downgrade(&ours), self.0.clone());
        std::thread::spawn(move || {
            let mut every = Every::default();
            while there.upgrade().is_some() && !pretend.stops.swap(false, Ordering::Relaxed) {
                every.next();
                let mut samples = [[0.; 2]; FRAME];
                fill(&mut samples);
                pretend.played.lock().unwrap().extend(samples.iter().map(|it| it[0]));
            }
        });
        Ok(Box::new(ours))
    }

    /// As large as cameras are that have only one size, its left half bright and its right half dark.
    fn camera(
        &self,
        chosen: Option<&str>,
        mut on_seen: OnSeen,
    ) -> Result<Box<dyn Send>, voicaw_camera::Error> {
        if let Some(why) = self.0.refuses_camera.lock().unwrap().take() {
            return Err(why);
        }
        let ours = Arc::new(());
        let (there, pretend) = (Arc::downgrade(&ours), self.0.clone());
        pretend.cameras.lock().unwrap().push((chosen.map(str::to_owned), there.clone()));
        std::thread::spawn(move || {
            let (row, rows) = (1920, 1080);
            let brightness = [vec![BRIGHT; row / 2], vec![DARK; row / 2]].concat().repeat(rows);
            let colour = vec![128; row * rows / 2];
            while there.upgrade().is_some() {
                if pretend.camera_is_lost.swap(false, Ordering::Relaxed) {
                    return on_seen(Seen::Lost);
                }
                let (size, brightness) = ((row as u32, rows as u32), &brightness);
                on_seen(Seen::Picture(Picture { size, brightness, colour: &colour, row }));
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        Ok(Box::new(ours))
    }

    fn screen(
        &self,
        source: Source,
        quality: voicaw_screen::Quality,
        on_picture: OnPicture,
        on_trouble: OnTrouble,
    ) -> BoxFuture<'static, Sharing> {
        let pretend = self.0.clone();
        *pretend.game.lock().unwrap() = matches!(source, Source::Game(_)).then_some(on_trouble);
        Box::pin(async move {
            if source == GONE {
                return Err(voicaw_screen::Error::Gone);
            }
            #[cfg(target_os = "linux")]
            if source == Source::Asked {
                let asked = Arc::new(());
                *pretend.asks.lock().unwrap() = Arc::downgrade(&asked);
                let says = loop {
                    if let Some(says) = pretend.says.lock().unwrap().take() {
                        break says;
                    }
                    sleep(Duration::from_millis(10)).await;
                };
                if !says {
                    return Ok(None);
                }
            }
            Ok(Some(pretend.share((source, quality), on_picture)))
        })
    }

    fn others(&self, whose: Whose, mut on_sound: OnSound) -> Result<Box<dyn Send>, Error> {
        assert_eq!(whose, Whose::AllButOurs);
        if self.0.refuses_others.load(Ordering::Relaxed) {
            return Err(Error::NotAllowed);
        }
        let ours = Arc::new(());
        let there = Arc::downgrade(&ours);
        *self.0.others.lock().unwrap() = there.clone();
        std::thread::spawn(move || {
            let mut every = Every::default();
            while there.upgrade().is_some() {
                on_sound(&tone(PROGRAMS, every.next()).map(|it| [it; 2]));
            }
        });
        Ok(Box::new(ours))
    }
}

impl Pretend {
    /// A window that's bright to the left and dark to the right.
    fn share(
        self: Arc<Self>,
        (source, quality): (Source, voicaw_screen::Quality),
        mut on_picture: OnPicture,
    ) -> Box<dyn Send> {
        let ours = Arc::new(());
        let there = Arc::downgrade(&ours);
        self.screens.lock().unwrap().push((source, quality, there.clone()));
        std::thread::spawn(move || {
            let (width, height) = (960, 540);
            let brightness = [vec![BRIGHT; 480], vec![DARK; 480]].concat().repeat(height);
            let colour = vec![128; width * height / 2];
            while there.upgrade().is_some() && !self.screen_is_gone.swap(false, Ordering::Relaxed) {
                on_picture(voicaw_screen::Picture {
                    width: width as u32,
                    height: height as u32,
                    brightness: &brightness,
                    brightness_row: width,
                    colour: &colour,
                    colour_row: width,
                    took: Duration::ZERO,
                });
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        Box::new(ours)
    }
}

/// Every 10 ms, and which one it is.
struct Every(std::time::Instant, usize);

impl Default for Every {
    fn default() -> Self {
        Self(std::time::Instant::now(), 0)
    }
}

impl Every {
    fn next(&mut self) -> usize {
        self.1 += 1;
        let at = self.0 + Duration::from_millis(10) * self.1 as u32;
        std::thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
        self.1
    }
}

/// The app.
struct App {
    pretend: Arc<Pretend>,
    orders: UnboundedSender<Order>,
    wishes: watch::Sender<Wishes>,
    now: watch::Receiver<Option<Now>>,
    told: UnboundedReceiver<(String, Told)>,
}

fn enter(port: u16, call: &str, token: String) -> Order {
    let address = format!("ws://127.0.0.1:{port}");
    let limit = Limit::NONE;
    let bits = watch::channel(BITS_PER_SECOND).1;
    Order::Enter(Room { call: call.into(), address, token, key: Some(KEY.into()), limit, bits })
}

/// It's all sent as it is, with these.
fn choice(also: serde_json::Value) -> Choice {
    let mut json = json!({
        "echo_cancelling": false, "automatic_gain": false, "noise": "off", "opens_for_speech": false,
        "sensitivity": -100,
    });
    json.as_object_mut().unwrap().extend(also.as_object().unwrap().clone());
    serde_json::from_value(json).unwrap()
}

impl App {
    fn start(first: Order) -> Self {
        let pretend = Arc::new(Pretend::default());
        let (orders, given) = unbounded_channel();
        let wishes = Wishes { choice: choice(json!({})), ..Wishes::default() };
        let (wishes, wished) = watch::channel(wishes);
        let (say, now) = watch::channel(None);
        let (tell, told) = unbounded_channel();
        let ways = Arc::new(Computer(pretend.clone()));
        tokio::spawn(run((first, given), ways, wished, say, tell));
        Self { pretend, orders, wishes, now, told }
    }

    async fn is(&mut self, what: &str, is_it: impl Fn(&Now) -> bool) {
        let is_it = |now: &Option<Now>| now.as_ref().is_some_and(&is_it);
        if timeout(SOON, self.now.wait_for(is_it)).await.is_err() {
            panic!("{what}: {:?}", self.now.borrow());
        }
    }

    /// What came of the next one that ends without having been told to.
    async fn ends(&mut self) -> (String, Told) {
        loop {
            let told = timeout(SOON, self.told.recv()).await.unwrap().unwrap();
            if told.1 != Told::Entered {
                return told;
            }
        }
    }

    fn wish(&self, change: impl FnOnce(&mut Wishes)) {
        self.wishes.send_modify(change);
    }

    /// Waits until this many have been turned on, and the last one is on or not.
    async fn has_microphone(&self, count: usize, is_on: bool) {
        until("the microphone", || {
            let all = self.pretend.microphones.lock().unwrap();
            let last = all.last().is_some_and(|(_, it)| it.strong_count() > 0);
            all.len() == count && last == is_on
        })
        .await;
    }

    /// Waits until the other's voice is played this loud.
    async fn plays(&self, loudness: f32) {
        until("what's played", || {
            let mut played = self.pretend.played.lock().unwrap();
            if played.len() < 10 * FRAME {
                return false;
            }
            let heard = loud(THEIRS, &played.split_off(0)[..10 * FRAME]);
            (heard - loudness).abs() < 0.05
        })
        .await;
    }
}

async fn until(what: &str, is_it: impl Fn() -> bool) {
    let waiting = async {
        while !is_it() {
            sleep(Duration::from_millis(20)).await;
        }
    };
    assert!(timeout(SOON, waiting).await.is_ok(), "{what} isn't so");
}

/// How large a picture of ours was, and how bright to the left and to the right.
type Picked = ((u32, u32), [u8; 2]);

/// Somebody else in it, who says something all the time.
struct Other {
    call: Arc<Call>,
    /// How loud the last 100 ms of us were.
    hears: watch::Receiver<f32>,
    is_talking: Arc<AtomicBool>,
    /// The last one, or None while none come.
    sees: watch::Receiver<Option<Picked>>,
    /// How loud what comes with our screen is, or None while none does.
    hears_screen: watch::Receiver<Option<f32>>,
}

impl Other {
    async fn join(server: &Server, who: &str, key: Option<&[u8; 32]>) -> Self {
        let (call, events) = server.join(who, key).await;
        let voice = call.speak(64_000).await.unwrap();
        let is_talking = Arc::new(AtomicBool::new(true));
        tokio::spawn(say(voice, is_talking.clone()));
        let (hear, hears) = watch::channel(0.);
        let (see, sees) = watch::channel(None);
        let (hear_screen, hears_screen) = watch::channel(None);
        tokio::spawn(listen(events, hear, see, hear_screen));
        Self { call: Arc::new(call), hears, is_talking, sees, hears_screen }
    }

    async fn hears(&mut self, is_it: impl Fn(f32) -> bool) {
        let heard = timeout(SOON, self.hears.wait_for(|loud| is_it(*loud))).await.is_ok();
        assert!(heard, "we're {} loud", *self.hears.borrow());
    }

    async fn sees_us(&self, is_it: impl Fn(Option<bool>) -> bool) {
        let muted = || self.call.others().iter().find(|it| it.id == "us").map(|it| it.is_muted);
        until("what the other sees of us", || is_it(muted())).await;
    }
}

async fn say(voice: Voice, is_talking: Arc<AtomicBool>) {
    let mut every = tokio::time::interval(Duration::from_millis(10));
    let mut at = 0;
    loop {
        every.tick().await;
        at += 1;
        let is_talking = is_talking.load(Ordering::Relaxed);
        voice.send(&if is_talking { tone(THEIRS, at) } else { [0.; FRAME] });
    }
}

async fn listen(
    mut events: Events,
    hear: watch::Sender<f32>,
    see: watch::Sender<Option<Picked>>,
    hear_screen: watch::Sender<Option<f32>>,
) {
    let (hear, see, hear_screen) = (Arc::new(hear), Arc::new(see), Arc::new(hear_screen));
    loop {
        match events.next().await {
            Event::Sound { what: What::ScreenSound, mut sound, .. } => {
                let hear = hear_screen.clone();
                tokio::spawn(async move {
                    let mut heard = Vec::new();
                    while let Some(frame) = sound.next().await {
                        heard.extend(frame.iter().step_by(2).map(|it| f32::from(*it) / 32768.));
                        if heard.len() >= 10 * FRAME {
                            hear.send_replace(Some(loud(PROGRAMS, &std::mem::take(&mut heard))));
                        }
                    }
                    hear.send_replace(None);
                });
            }
            Event::Sound { from, mut sound, .. } if from == "us" => {
                let hear = hear.clone();
                tokio::spawn(async move {
                    let mut heard = Vec::new();
                    while let Some(frame) = sound.next().await {
                        heard.extend(frame.iter().step_by(2).map(|it| f32::from(*it) / 32768.));
                        if heard.len() >= 10 * FRAME {
                            hear.send_replace(loud(OURS, &std::mem::take(&mut heard)));
                        }
                    }
                });
            }
            Event::Pictures { from, mut pictures, .. } if from == "us" => {
                let see = see.clone();
                tokio::spawn(async move {
                    while let Some(picture) = pictures.next().await {
                        let (width, height) = (picture.width(), picture.height());
                        let middle = (picture.strides().0 * height / 2) as usize;
                        let row = &picture.data().0[middle..];
                        let sides = [width / 4, width * 3 / 4].map(|at| row[at as usize]);
                        see.send_replace(Some(((width, height), sides)));
                    }
                    see.send_replace(None);
                });
            }
            Event::Over(_) => return,
            _ => {}
        }
    }
}

const TALKS: fn(f32) -> bool = |loud| loud > 0.2;
const SILENT: fn(f32) -> bool = |loud| loud < 0.01;

fn has(now: &Now, who: &str) -> bool {
    now.speaking.contains(who)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn we_hear_and_are_heard_as_we_wish() {
    let server = Server::start();
    let mut other = Other::join(&server, "other", Some(&KEY)).await;
    let mut app = App::start(enter(server.1, "one", Server::token("us")));
    app.is("in it", |now| now.stage == Stage::Connected && now.others.len() == 1).await;
    app.is("both speak", |now| has(now, "us") && has(now, "other")).await;
    other.hears(TALKS).await;
    app.plays(0.3).await;

    // As loud as we want them, and not at all.
    app.wish(|it| it.choice = choice(json!({ "output_volume": 0.5 })));
    app.plays(0.15).await;
    app.wish(|it| {
        it.volumes =
            [(("other".into(), What::Voice), 1.6), (("nobody".into(), What::Voice), 0.)].into()
    });
    app.plays(0.24).await;
    app.wish(|it| it.volumes.clear());
    app.wish(|it| it.muting.toggle_deafened());
    app.plays(0.).await;
    other.sees_us(|muted| muted == Some(true)).await;
    other.hears(SILENT).await;
    app.is("only they speak", |now| !has(now, "us") && has(now, "other")).await;
    // The microphone isn't on for nothing.
    app.has_microphone(1, false).await;
    app.wish(|it| it.muting.toggle_deafened());
    app.plays(0.15).await;
    app.has_microphone(2, true).await;
    other.sees_us(|muted| muted == Some(false)).await;
    other.hears(TALKS).await;
    other.is_talking.store(false, Ordering::Relaxed);
    app.is("only we speak", |now| has(now, "us") && !has(now, "other")).await;

    // Another microphone, and other speakers.
    let chosen = json!({ "microphone": "headset", "speakers": "headphones" });
    app.wish(|it| it.choice = choice(chosen.clone()));
    app.has_microphone(3, true).await;
    other.hears(TALKS).await;
    until("other speakers", || app.pretend.speakers.lock().unwrap().len() == 2).await;
    // Both are unplugged.
    app.pretend.is_lost.store(true, Ordering::Relaxed);
    app.pretend.stops.store(true, Ordering::Relaxed);
    app.has_microphone(4, true).await;
    until("speakers again", || app.pretend.speakers.lock().unwrap().len() == 3).await;
    other.is_talking.store(true, Ordering::Relaxed);
    app.plays(0.3).await;
    other.hears(TALKS).await;
    let named = |it: &Option<String>| it.as_deref().unwrap_or("usual").to_owned();
    let used: Vec<_> =
        app.pretend.microphones.lock().unwrap().iter().map(|(it, _)| named(it)).collect();
    assert_eq!(used, ["usual", "usual", "headset", "headset"]);
    let used: Vec<_> = app.pretend.speakers.lock().unwrap().iter().map(named).collect();
    assert_eq!(used, ["usual", "headphones", "headphones"]);

    // Held to talk. The microphone stays on, and they don't see it as being muted.
    let mut chosen = chosen;
    chosen["is_push_to_talk"] = json!(true);
    chosen["push_to_talk_delay"] = json!(300);
    app.wish(|it| it.choice = choice(chosen));
    other.hears(SILENT).await;
    app.is("the key isn't held", |now| !has(now, "us")).await;
    app.wish(|it| it.is_key_held = true);
    other.hears(TALKS).await;
    app.wish(|it| it.is_key_held = false);
    sleep(Duration::from_millis(100)).await;
    let is_sent = |now: &Option<Now>| now.as_ref().is_some_and(|now| now.is_held && has(now, "us"));
    assert!(is_sent(&app.now.borrow()), "it's cut off");
    other.hears(SILENT).await;
    app.is("it's let go", |now| !now.is_held).await;
    // The button does the same, and the one may be let go while the other's held.
    app.wish(|it| (it.is_key_held, it.is_button_held) = (true, true));
    app.wish(|it| it.is_key_held = false);
    other.hears(TALKS).await;
    app.wish(|it| it.is_button_held = false);
    other.hears(SILENT).await;
    app.has_microphone(4, true).await;
    assert!(!other.call.others()[0].is_muted);

    app.orders.send(Order::Leave).unwrap();
    other.sees_us(|there| there.is_none()).await;
    until("nothing's on", || app.now.borrow().is_none()).await;
    app.has_microphone(4, false).await;
    assert_eq!(app.told.try_recv().unwrap().1, Told::Entered);
    assert!(app.told.try_recv().is_err(), "we were told to leave");
}

/// Green pictures, as cameras and screens are sent, until it's dropped.
async fn film(shown: Shown, (width, height): (u32, u32)) {
    let mut every = tokio::time::interval(Duration::from_millis(50));
    let brightness = vec![145; (width * height) as usize];
    let colour = [54, 34].repeat((width * height / 4) as usize);
    let row = width as usize;
    loop {
        every.tick().await;
        shown.send((width, height), (&brightness, row), (&colour, row));
    }
}

impl App {
    /// Waits until somebody's is shown, made as large as this from one that large.
    async fn shows(&mut self, what: What, natural: (u32, u32), size: (i32, i32)) {
        self.is("it comes", |now| now.sights.iter().any(|it| it.is_of("other", what))).await;
        let now = self.now.borrow().clone().unwrap();
        let sight = now.sights.iter().find(|it| it.is_of("other", what)).unwrap();
        until("a picture of that size", || {
            let Some(seen) = sight.seen() else { return false };
            let made = seen.image.size(0);
            let pixel: Vec<_> = seen.image.as_bytes(0).unwrap()[..4].to_vec();
            assert!(pixel[1] > 200 && pixel[0].max(pixel[2]) < 60 && pixel[3] == 255, "{pixel:?}");
            seen.natural == natural && (made.width.0, made.height.0) == size
        })
        .await;
    }

    fn fit(&self, what: What, width: u32, height: u32) {
        let now = self.now.borrow().clone().unwrap();
        let sight = now.sights.iter().find(|it| it.is_of("other", what)).unwrap();
        sight.fit(Space { width, height, is_filled: false });
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_others_show_is_seen_once_its_wanted() {
    const SCREEN: (u32, u32) = (960, 540);
    let server = Server::start();
    let other = Other::join(&server, "other", Some(&KEY)).await;
    let (width, height) = SCREEN;
    let about = Showing { width, height, per_second: 20, bits_per_second: 2_000_000 };
    let screen = tokio::spawn(film(other.call.show_screen(&about).await.unwrap(), SCREEN));
    let mut app = App::start(enter(server.1, "one", Server::token("us")));
    app.is("a screen there is", |now| now.others.iter().any(|it| it.shares_screen)).await;
    assert!(!app.now.borrow().as_ref().unwrap().session.is_empty());
    sleep(Duration::from_millis(500)).await;
    let sights = |now: &Now| now.sights.len();
    app.is("it doesn't come by itself", |now| sights(now) == 0).await;

    app.wish(|it| it.watching = Some("other".into()));
    app.is("it comes", |now| sights(now) == 1).await;
    app.fit(What::Screen, 480, 400);
    app.shows(What::Screen, SCREEN, (480, 270)).await;
    // Larger than it is isn't any sharper.
    app.fit(What::Screen, 4000, 4000);
    app.shows(What::Screen, SCREEN, (960, 540)).await;
    app.wish(|it| it.quality = ViewQuality::Low);
    app.shows(What::Screen, (480, 270), (480, 270)).await;
    app.wish(|it| it.quality = ViewQuality::Auto);
    app.shows(What::Screen, SCREEN, (960, 540)).await;
    // Nothing moves on it any more: the last there was is still made to fit.
    screen.abort();
    sleep(Duration::from_millis(200)).await;
    app.fit(What::Screen, 240, 135);
    app.shows(What::Screen, SCREEN, (240, 135)).await;

    let camera = other.call.show_camera(&Showing::CAMERA).await.unwrap();
    let size = (Showing::CAMERA.width, Showing::CAMERA.height);
    let filming = tokio::spawn(film(camera, size));
    app.is("a camera", |now| now.others[0].camera == Camera::On && sights(now) == 1).await;
    app.wish(|it| it.cameras = [("other".into(), (320, 180))].into());
    app.is("it comes too", |now| sights(now) == 2).await;
    app.fit(What::Camera, 320, 180);
    app.shows(What::Camera, (320, 180), (320, 180)).await;

    app.wish(|it| it.watching = None);
    app.is("only the camera", |now| sights(now) == 1 && now.sights[0].is_of("other", What::Camera))
        .await;
    filming.abort();
    other.call.stop(What::Camera).await.unwrap();
    app.is("nothing any more", |now| sights(now) == 0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_goes_wrong_is_told() {
    let server = Server::start();
    let token = || Server::token("us");
    // One after the other: only the last one counts.
    let mut app = App::start(enter(server.1, "one", "nobody's".into()));
    app.orders.send(enter(server.1, "two", "nobody's".into())).unwrap();
    let told = app.ends().await;
    assert_eq!(told, ("two".into(), Told::NotEntered));
    assert!(app.now.borrow().is_none());

    *app.pretend.refuses.lock().unwrap() = Some(Error::NotAllowed);
    app.orders.send(enter(server.1, "three", token())).unwrap();
    app.is("no microphone", |now| now.trouble == Some(Trouble::Blocked)).await;
    // It isn't asked for again and again, but once somebody wants to be heard again.
    app.wish(|it| it.choice = choice(json!({ "input_volume": 0.5 })));
    sleep(Duration::from_millis(200)).await;
    assert!(app.pretend.microphones.lock().unwrap().is_empty());
    app.wish(|it| it.muting.mute());
    sleep(Duration::from_millis(50)).await;
    // The same again is told again.
    *app.pretend.refuses.lock().unwrap() = Some(Error::NotAllowed);
    app.wish(|it| it.muting.toggle_silent());
    app.is("trouble again", |now| now.failures == 2 && now.trouble.is_some()).await;
    app.wish(|it| it.muting.mute());
    sleep(Duration::from_millis(50)).await;
    app.wish(|it| it.muting.toggle_silent());
    app.is("a microphone", |now| now.trouble.is_none() && has(now, "us")).await;

    // The same person comes with something else.
    let (elsewhere, _events) = server.join("us", Some(&KEY)).await;
    let told = app.ends().await;
    assert_eq!(told, ("three".into(), Told::Out(Ended::Elsewhere)));
    elsewhere.leave().await.unwrap();

    app.orders.send(enter(server.1, "four", token())).unwrap();
    app.is("in it again", |now| now.stage == Stage::Connected).await;
    let _spy = Other::join(&server, "spy", None).await;
    let told = app.ends().await;
    assert_eq!(told, ("four".into(), Told::Unencrypted));
    app.has_microphone(2, false).await;
    assert!(app.now.borrow().is_none());
    let played = app.pretend.played.lock().unwrap();
    assert!(loud(THEIRS, &played) < 0.001, "it was played");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_voice_channel_has_no_key_and_may_sound_better() {
    let server = Server::start();
    let (better, bits) = watch::channel(BITS_PER_SECOND);
    let Order::Enter(room) = enter(server.1, "channel 5", Server::token("us")) else { panic!() };
    let mut app = App::start(Order::Enter(Room { key: None, bits, ..room }));
    let told = timeout(SOON, app.told.recv()).await.unwrap().unwrap();
    assert_eq!(told, ("channel 5".into(), Told::Entered));
    let mut other = Other::join(&server, "other", None).await;
    other.hears(|loud| loud > 0.2).await;
    app.plays(0.3).await;

    better.send_replace(128_000);
    app.has_microphone(2, true).await;
    sleep(Duration::from_millis(300)).await;
    other.hears(|loud| loud > 0.2).await;
    // The same again changes nothing, and muted it stays so.
    better.send_replace(128_000);
    app.wish(|it| it.muting.mute());
    app.has_microphone(2, false).await;
    better.send_replace(64_000);
    sleep(Duration::from_millis(300)).await;
    app.has_microphone(2, false).await;
    other.sees_us(|muted| muted != Some(false)).await;
    app.wish(|it| it.muting.toggle_silent());
    other.hears(|loud| loud > 0.2).await;
    other.sees_us(|muted| muted == Some(false)).await;

    let (elsewhere, _events) = server.join("us", None).await;
    assert_eq!(app.ends().await, ("channel 5".into(), Told::Out(Ended::Elsewhere)));
    elsewhere.leave().await.unwrap();
}

/// Waits until we see ourselves, as in a mirror.
async fn we_are_seen(app: &mut App) {
    app.is("our camera", |now| now.has_camera && now.sights.len() == 1).await;
    let sight = app.now.borrow().as_ref().unwrap().sights[0].clone();
    assert!(sight.is_of("us", What::Camera));
    sight.fit(Space { width: 320, height: 180, is_filled: false });
    until("a picture of ourselves", || sight.seen().is_some()).await;
    let seen = sight.seen().unwrap();
    let size = seen.image.size(0);
    assert_eq!((seen.natural, size.width.0, size.height.0), ((1280, 720), 320, 180));
    let row = &seen.image.as_bytes(0).unwrap()[320 * 4 * 90..];
    assert!(row[80 * 4] < 60 && row[240 * 4] > 200, "{} {}", row[80 * 4], row[240 * 4]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn our_camera_is_seen_while_its_wanted() {
    let server = Server::start();
    let mut other = Other::join(&server, "other", Some(&KEY)).await;
    other.call.watch("us", What::Camera, Some(Size::Full));
    let mut app = App::start(enter(server.1, "one", Server::token("us")));
    app.is("we may", |now| now.stage == Stage::Connected && now.allowed.camera).await;
    let press = |call: &str, press| Some(Wished { call: call.into(), press });
    let last = |app: &App| {
        let all = app.pretend.cameras.lock().unwrap();
        all.last().map(|it| (all.len(), it.0.clone(), it.1.strong_count() > 0))
    };
    // It was turned on in another call.
    app.wish(|it| it.camera = press("another", 1));
    sleep(Duration::from_millis(300)).await;
    assert_eq!(last(&app), None);

    app.wish(|it| it.camera = press("one", 2));
    we_are_seen(&mut app).await;
    // The others get it as it is, and no larger than a call has them.
    let is_whole = |seen: &Option<Picked>| {
        seen.is_some_and(|(size, [left, right])| {
            size == (1280, 720) && left.abs_diff(BRIGHT) < 9 && right.abs_diff(DARK) < 9
        })
    };
    let came = timeout(SOON, other.sees.wait_for(is_whole)).await.is_ok();
    assert!(came, "{:?}", *other.sees.borrow());
    let camera =
        |other: &Other| other.call.others().iter().find(|it| it.id == "us").map(|it| it.camera);
    assert_eq!(camera(&other), Some(Camera::On));

    // Another camera, without a gap for the others.
    let chosen = |name: &str| choice(json!({ "camera": name }));
    app.wish(|it| it.choice = chosen("second"));
    until("the second", || last(&app) == Some((2, Some("second".into()), true))).await;
    we_are_seen(&mut app).await;
    assert_eq!(camera(&other), Some(Camera::On));
    // It's unplugged, and there's one that works.
    app.pretend.camera_is_lost.store(true, Ordering::Relaxed);
    until("it's looked for again", || last(&app).unwrap().0 == 3).await;
    we_are_seen(&mut app).await;
    assert!(app.now.borrow().as_ref().unwrap().camera_trouble.is_none());

    app.wish(|it| it.camera = None);
    app.is("it's off", |now| !now.has_camera && now.sights.is_empty()).await;
    assert!(!last(&app).unwrap().2);
    until("nobody sees it", || camera(&other) == Some(Camera::Off)).await;

    // It fails, and isn't tried again until somebody asks.
    *app.pretend.refuses_camera.lock().unwrap() = Some(voicaw_camera::Error::NoCamera);
    app.wish(|it| it.camera = press("one", 3));
    app.is("why", |now| now.camera_trouble == Some((3, Trouble::Missing))).await;
    app.wish(|it| it.choice = choice(json!({})));
    sleep(Duration::from_millis(300)).await;
    assert_eq!(last(&app).unwrap().0, 3);
    assert!(!app.now.borrow().as_ref().unwrap().has_camera);
    app.wish(|it| it.camera = press("one", 4));
    we_are_seen(&mut app).await;
    app.is("it's all well", |now| now.camera_trouble.is_none()).await;
    let came = timeout(SOON, other.sees.wait_for(is_whole)).await.is_ok();
    assert!(came, "{:?}", *other.sees.borrow());
    // It's off when we leave.
    app.orders.send(Order::Leave).unwrap();
    until("its light is off", || !last(&app).unwrap().2).await;
}

/// Whether the other one is told that we share a screen.
fn is_shared(other: &Other) -> bool {
    other.call.others().iter().any(|it| it.id == "us" && it.shares_screen)
}

impl App {
    /// Those that were shared, and whether the last still is.
    fn screens(&self) -> (usize, bool) {
        let all = self.pretend.screens.lock().unwrap();
        (all.len(), all.last().is_some_and(|it| it.2.strong_count() > 0))
    }

    fn share(&self, press: usize, source: Source) {
        self.share_with(press, source, None);
    }

    fn share_with(&self, press: usize, source: Source, sound: Option<Whose>) {
        let wished = Wished { call: "one".into(), press };
        let quality = Quality { rate: Rate::Fast, ..Quality::default() };
        self.wish(|it| it.screen = Some(Shared { wished, source, quality, sound }));
    }

    /// Waits until ours is over, for us and for the other one.
    async fn shares_nothing(&mut self, other: &Other) {
        self.is("it's over", |now| !now.has_screen && now.sights.is_empty()).await;
        assert!(!self.screens().1);
        until("nobody sees it", || !is_shared(other)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn our_screen_is_seen_until_its_over() {
    let server = Server::start();
    let mut other = Other::join(&server, "other", Some(&KEY)).await;
    other.call.watch("us", What::Screen, Some(Size::Full));
    // The server lets nobody send more than 30 a second.
    let Order::Enter(mut room) = enter(server.1, "one", Server::token("us")) else { panic!() };
    room.limit = Limit::of(Quality { rate: Rate::Smooth, ..Quality::default() });
    let mut app = App::start(Order::Enter(room));
    app.is("we may", |now| now.stage == Stage::Connected && now.allowed.screen).await;

    app.share(1, WINDOW);
    app.is("it's shared", |now| now.has_screen && now.sights.len() == 1).await;
    let is_it = |seen: &Option<Picked>| {
        seen.is_some_and(|(size, [left, right])| {
            size == (960, 540) && left.abs_diff(BRIGHT) < 9 && right.abs_diff(DARK) < 9
        })
    };
    let came = timeout(SOON, other.sees.wait_for(is_it)).await.is_ok();
    assert!(came, "{:?}", *other.sees.borrow());
    let taken = app.pretend.screens.lock().unwrap()[0].1;
    assert_eq!(taken, voicaw_screen::Quality { height: Some(1080), per_second: 30 });
    // We see it too, and not as in a mirror.
    let sight = app.now.borrow().as_ref().unwrap().sights[0].clone();
    assert!(sight.is_of("us", What::Screen));
    sight.fit(Space { width: 320, height: 180, is_filled: false });
    until("a picture of it", || sight.seen().is_some()).await;
    let seen = sight.seen().unwrap();
    let row = &seen.image.as_bytes(0).unwrap()[320 * 4 * 90..];
    assert!(row[80 * 4] > 200 && row[240 * 4] < 60, "{} {}", row[80 * 4], row[240 * 4]);

    // The window's closed. It doesn't come back by itself.
    app.pretend.screen_is_gone.store(true, Ordering::Relaxed);
    app.shares_nothing(&other).await;
    app.wish(|it| it.quality = ViewQuality::Low);
    sleep(Duration::from_millis(300)).await;
    assert_eq!(app.screens(), (1, false));
    assert!(app.now.borrow().as_ref().unwrap().screen_trouble.is_none());

    // Another one, and then something else right away.
    app.share(2, WINDOW);
    app.is("it's shared again", |now| now.has_screen).await;
    app.share(3, Source::This(Id::Screen(1)));
    until("the other", || app.screens() == (3, true)).await;
    app.is("the other is shared", |now| now.has_screen && now.sights.len() == 1).await;
    until("it's seen", || is_shared(&other)).await;
    app.wish(|it| it.screen = None);
    app.shares_nothing(&other).await;

    app.share(4, GONE);
    app.is("why", |now| now.screen_trouble == Some((4, Unshared::Screen))).await;
    assert!(!app.now.borrow().as_ref().unwrap().has_screen);

    #[cfg(target_os = "linux")]
    the_desktop_asks(&mut app, &other).await;

    a_game_or_its_window(&mut app, &other).await;

    its_sound_goes_with_it(&mut app, &mut other).await;

    app.share(12, WINDOW);
    app.is("it's all well", |now| now.has_screen && now.screen_trouble.is_none()).await;
    app.orders.send(Order::Leave).unwrap();
    until("it's over when we leave", || !app.screens().1).await;
}

async fn a_game_or_its_window(app: &mut App, other: &Other) {
    let pretend = app.pretend.clone();
    let says = |why| pretend.game.lock().unwrap().as_mut().unwrap()(why);
    app.share(8, Source::Game(7));
    app.is("it's shared", |now| now.has_screen && now.screen_trouble.is_none()).await;
    // Its window still is.
    says(Unhooked::Elevated);
    let why = Some((8, Unshared::Game(Unhooked::Elevated)));
    app.is("why", |now| now.has_screen && now.screen_trouble == why).await;
    until("it's seen", || is_shared(other)).await;
    // Nothing is any more, and it's still said why.
    says(Unhooked::Lost);
    pretend.screen_is_gone.store(true, Ordering::Relaxed);
    app.shares_nothing(other).await;
    let why = Some((8, Unshared::Game(Unhooked::Lost)));
    assert_eq!(app.now.borrow().as_ref().unwrap().screen_trouble, why);
}

async fn its_sound_goes_with_it(app: &mut App, other: &mut Other) {
    let pretend = app.pretend.clone();
    let is_heard = || pretend.others.lock().unwrap().strong_count() > 0;
    other.call.watch("us", What::ScreenSound, Some(Size::Full));
    app.share_with(9, WINDOW, Some(Whose::AllButOurs));
    let comes = other.hears_screen.wait_for(|it| it.is_some_and(TALKS));
    assert!(timeout(SOON, comes).await.is_ok());
    // It ends with the window.
    pretend.screen_is_gone.store(true, Ordering::Relaxed);
    app.shares_nothing(other).await;
    assert!(!is_heard());
    let ends = other.hears_screen.wait_for(Option::is_none);
    assert!(timeout(SOON, ends).await.is_ok());

    // Without it the screen's still shared, and we're told.
    pretend.refuses_others.store(true, Ordering::Relaxed);
    app.share_with(10, WINDOW, Some(Whose::AllButOurs));
    app.is("no sound", |now| now.screen_trouble == Some((10, Unshared::Sound))).await;
    assert!(app.now.borrow().as_ref().unwrap().has_screen);
    until("it's seen", || is_shared(other)).await;
    pretend.refuses_others.store(false, Ordering::Relaxed);
    // Nobody asked for it.
    app.share(11, WINDOW);
    until("another", || app.screens().1 && !is_heard()).await;
    app.is("it's all well", |now| now.has_screen && now.screen_trouble.is_none()).await;
}

#[cfg(target_os = "linux")]
async fn the_desktop_asks(app: &mut App, other: &Other) {
    let pretend = app.pretend.clone();
    let is_asked = || pretend.asks.lock().unwrap().strong_count() > 0;
    let before = app.screens().0;
    // The person thinks about it, and stops it here instead.
    app.share(5, Source::Asked);
    until("it asks", is_asked).await;
    app.wish(|it| it.screen = None);
    until("it doesn't any more", || !is_asked()).await;
    // They choose nothing: that's no trouble, and they aren't asked again.
    app.share(6, Source::Asked);
    until("it asks again", is_asked).await;
    *pretend.says.lock().unwrap() = Some(false);
    until("it's answered", || !is_asked()).await;
    sleep(Duration::from_millis(300)).await;
    assert!(!is_asked() && app.screens().0 == before && !is_shared(other));
    let now = app.now.borrow().clone().unwrap();
    assert!(!now.has_screen && now.screen_trouble.is_none(), "{now:?}");

    *pretend.says.lock().unwrap() = Some(true);
    app.share(7, Source::Asked);
    app.is("what they chose", |now| now.has_screen).await;
    until("it's seen", || is_shared(other)).await;
    app.wish(|it| it.screen = None);
    app.shares_nothing(other).await;
}
