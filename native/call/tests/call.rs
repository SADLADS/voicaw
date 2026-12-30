//! Two in a call on a LiveKit server of the test's own, and one with the wrong key. The server is
//! `VOICAW_LIVEKIT`, or this computer's `~/livekit/livekit-server`.
#![allow(clippy::unwrap_used)]

use std::f32::consts::TAU;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use tokio::task::JoinHandle;
use tokio::time::{interval, sleep, timeout};
use voicaw_call::{
    Allowed, Call, Camera, Ended, Event, Events, FRAME, Person, RATE, Showing, Shown, Size,
    Speaking, VideoBuffer, Voice, What,
};

const SECRET: &str = "only-for-this-test-and-long-enough";
const SOON: Duration = Duration::from_secs(15);

/// As today's app sends a voice.
const VOICE: u64 = 64_000;

/// Its port, and what it has said.
struct Server(Child, u16, Arc<Mutex<String>>, String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Of this computer in its network, where a call comes from: Windows may not carry anything from there to 127.0.0.1.
fn own_address() -> IpAddr {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    // Nothing's sent: it only finds out which way that would go. Without a network there's only this computer.
    let found = socket.connect("192.0.2.1:9").and_then(|()| socket.local_addr());
    found.map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |it| it.ip())
}

impl Server {
    fn start() -> Self {
        // One after another: Windows gives the ports that this one has just looked for to the other test's, and
        // both servers end, or one is taken for the other.
        static STARTING: Mutex<()> = Mutex::new(());
        let _alone = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
        // Another program may still take one before the server asks for it: it ends then.
        let until = Instant::now() + SOON;
        loop {
            // All at once, or they could be the same.
            let [port, tcp, udp] = {
                let tcp = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
                let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
                let [port, tcp] = tcp.each_ref().map(|it| it.local_addr().unwrap().port());
                [port, tcp, udp.local_addr().unwrap().port()]
            };
            let at = own_address();
            let config = format!(
                "port: {port}\nbind_addresses: [127.0.0.1]\nkeys: {{ test: {SECRET} }}\n\
                 rtc: {{ tcp_port: {tcp}, udp_port: {udp}, use_external_ip: false, node_ip: {at} }}\n\
                 logging: {{ level: info, pion_level: warn }}\n"
            );
            let mut server = Self(Self::run(&config), port, Arc::default(), config);
            if server.is_there(until) {
                return server;
            }
            assert!(Instant::now() < until, "the server keeps ending");
        }
    }

    fn run(config: &str) -> Child {
        let program = std::env::var_os("VOICAW_LIVEKIT").map_or_else(
            || std::env::home_dir().unwrap().join("livekit/livekit-server"),
            PathBuf::from,
        );
        let mut run = Command::new(program);
        run.args(["--config-body", config]).stdout(Stdio::null()).stderr(Stdio::piped());
        run.spawn().unwrap()
    }

    /// Waits until it answers. False if it ended instead.
    fn is_there(&mut self, until: Instant) -> bool {
        let (said, mut saying) = (self.2.clone(), self.0.stderr.take().unwrap());
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(length @ 1..) = saying.read(&mut bytes) {
                let text = String::from_utf8_lossy(&bytes[..length]);
                said.lock().unwrap_or_else(PoisonError::into_inner).push_str(&text);
            }
        });
        while self.0.try_wait().unwrap().is_none() {
            if TcpStream::connect(("127.0.0.1", self.1)).is_ok() {
                return true;
            }
            assert!(Instant::now() < until, "the server doesn't start");
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// Ends it without a word to anyone, and starts one in its place that knows nothing of its calls.
    fn start_again(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
        self.0 = Self::run(&self.3);
        assert!(self.is_there(Instant::now() + SOON), "the server ended");
    }

    async fn join(&self, who: &str, key: Option<&[u8; 32]>) -> (Call, Events) {
        self.join_through(self.1, who, key).await
    }

    async fn join_through(&self, port: u16, who: &str, key: Option<&[u8; 32]>) -> (Call, Events) {
        let until = SystemTime::now() + Duration::from_secs(600);
        let until = until.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        let claims = format!(
            r#"{{"iss":"test","sub":"{who}","name":"{who}'s name","exp":{until},"video":{{"roomJoin":true,"room":"test","canPublish":true,"canSubscribe":true}}}}"#
        );
        let encode = |bytes: &[u8]| BASE64_URL_SAFE_NO_PAD.encode(bytes);
        let signed =
            format!("{}.{}", encode(br#"{"alg":"HS256","typ":"JWT"}"#), encode(claims.as_bytes()));
        let mut signature = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        signature.update(signed.as_bytes());
        let token = format!("{signed}.{}", encode(&signature.finalize().into_bytes()));
        let joined = Call::join(&format!("ws://127.0.0.1:{port}"), &token, key).await;
        joined.unwrap_or_else(|error| {
            let said = self.2.lock().unwrap_or_else(PoisonError::into_inner);
            panic!(
                "{who} can't join: {error:?}. The server's port is {}, and it said:\n{said}",
                self.1
            )
        })
    }
}

type Change = Box<dyn Fn(&mut [u8]) + Send>;

/// A way to the server on which it says of everything that's encrypted that it isn't. Gives its port, and how often
/// it lied.
fn liar(server: u16) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let lies = Arc::new(AtomicUsize::new(0));
    let count = lies.clone();
    let pass = |mut from: TcpStream, mut to: TcpStream, change: Change| {
        std::thread::spawn(move || {
            let mut bytes = [0; 1 << 16];
            while let Ok(length @ 1..) = from.read(&mut bytes) {
                change(&mut bytes[..length]);
                if to.write_all(&bytes[..length]).is_err() {
                    break;
                }
            }
            let _ = to.shutdown(Shutdown::Write);
        });
    };
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let (client, count) = (client.unwrap(), count.clone());
            let server = TcpStream::connect(("127.0.0.1", server)).unwrap();
            pass(client.try_clone().unwrap(), server.try_clone().unwrap(), Box::new(|_| {}));
            let lie = move |bytes: &mut [u8]| {
                // LiveKit's `TrackInfo.encryption`, field 16, being GCM: made none.
                for at in 0..bytes.len().saturating_sub(2) {
                    if bytes[at..at + 3] == [0x80, 0x01, 0x01] {
                        bytes[at + 2] = 0;
                        count.fetch_add(1, Ordering::Relaxed);
                    }
                }
            };
            pass(server, client, Box::new(lie));
        }
    });
    (port, lies)
}

const SIZE: (u32, u32) = (640, 360);
/// Brightness, blue, red.
const COLOUR: [u8; 3] = [101, 94, 192];

/// A tone and a plain picture, until it's dropped.
async fn send(voice: Voice, screen: Shown) {
    let mut every = interval(Duration::from_millis(10));
    let (width, height) = (SIZE.0 as usize, SIZE.1 as usize);
    let brightness = vec![COLOUR[0]; width * height];
    let colour = COLOUR[1..].repeat(width * height / 4);
    let mut sent = 0;
    loop {
        every.tick().await;
        let frame: [f32; FRAME] = std::array::from_fn(|at| {
            let turns = ((sent * FRAME + at) % RATE as usize) as f32 * 440. / RATE as f32;
            0.3 * (turns * TAU).sin()
        });
        voice.send(&frame);
        if sent.is_multiple_of(5) {
            screen.send(SIZE, (&brightness, width), (&colour, width));
        }
        sent += 1;
    }
}

/// How loud what's heard is (dB), and the middle of a picture, as far as they come within `time`.
async fn receive(events: &mut Events, time: Duration) -> (Option<f32>, Option<[u8; 3]>) {
    let (mut loud, mut seen) = (None, None);
    let _ = timeout(time, async {
        while loud.is_none() || seen.is_none() {
            match events.next().await {
                Event::Sound { from, mut sound, .. } => {
                    assert_eq!(from, "one");
                    let listen = async {
                        while let Some(samples) = sound.next().await {
                            let power: f32 =
                                samples.iter().map(|it| (f32::from(*it) / 32768.).powi(2)).sum();
                            let now = 10. * (power / samples.len() as f32 + 1e-12).log10();
                            loud = Some(loud.unwrap_or(-120f32).max(now));
                            // It fades in.
                            if now > -15. {
                                return;
                            }
                        }
                    };
                    let _ = timeout(time / 2, listen).await;
                }
                Event::Pictures { from, mut pictures, .. } => {
                    assert_eq!(from, "one");
                    if let Ok(Some(picture)) = timeout(time / 2, pictures.next()).await {
                        let middle = |plane: &[u8]| plane[plane.len() / 2 + 20];
                        let (y, u, v) = picture.data();
                        seen = Some([middle(y), middle(u), middle(v)]);
                    }
                }
                Event::NotEncrypted { from } => panic!("{from} sends without a key"),
                Event::Over(why) => panic!("it ended: {why:?}"),
                _ => {}
            }
        }
    })
    .await;
    (loud, seen)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_those_with_the_key_hear_and_see() {
    let server = Server::start();
    let key = std::array::from_fn(|at| at as u8);
    let (one, _events) = server.join("one", Some(&key)).await;
    let about =
        Showing { width: SIZE.0, height: SIZE.1, per_second: 20, bits_per_second: 1_500_000 };
    let (voice, screen) = (one.speak(VOICE).await.unwrap(), one.show_screen(&about).await.unwrap());
    let sending = tokio::spawn(send(voice, screen));

    let (two, mut events) = server.join("two", Some(&key)).await;
    two.watch("one", What::Screen, Some(Size::Full));
    let (loud, seen) = receive(&mut events, SOON).await;
    // Half of 0.3 squared.
    let loud = loud.unwrap();
    assert!((loud + 13.5).abs() < 3., "{loud} dB");
    let seen = seen.unwrap();
    assert!(seen.iter().zip(COLOUR).all(|(seen, sent)| seen.abs_diff(sent) <= 4), "{seen:?}");
    two.leave().await.unwrap();

    let (other, mut events) = server.join("three", Some(&[7; 32])).await;
    other.watch("one", What::Screen, Some(Size::Full));
    let (loud, seen) = receive(&mut events, Duration::from_secs(6)).await;
    // Nothing, or silence.
    assert!(loud.is_none_or(|loud| loud < -80.), "heard with another key: {loud:?} dB");
    assert_eq!(seen, None, "seen with another key");
    sending.abort();
    one.leave().await.unwrap();
    sleep(Duration::from_millis(100)).await;
}

/// How much of what's heard within two seconds is the tone (440 Hz), on average. Noise has some of it too.
async fn tone_in(events: &mut Events) -> Option<f32> {
    let found = async {
        loop {
            if let Event::Sound { sound, .. } = events.next().await {
                return sound;
            }
        }
    };
    let mut sound = timeout(SOON, found).await.ok()?;
    let mut all = Vec::new();
    let listen = async {
        while let Some(samples) = sound.next().await {
            let (mut across, mut up, mut power) = (0., 0., 0.);
            for (at, pair) in samples.chunks(2).enumerate() {
                let (sample, turn) =
                    (f32::from(pair[0]) / 32768., at as f32 * 440. / RATE as f32 * TAU);
                across += sample * turn.cos();
                up += sample * turn.sin();
                power += sample * sample;
            }
            // Quieter than -50 dB is nothing to anyone.
            if power / FRAME as f32 > 1e-5 {
                let share = 2. * (across * across + up * up) / FRAME as f32 / power;
                all.push(share);
            }
        }
    };
    let _ = timeout(Duration::from_secs(2), listen).await;
    Some(all.iter().sum::<f32>() / all.len().max(1) as f32)
}

/// The first thing that `is_it` makes something of.
async fn until<T>(events: &mut Events, mut is_it: impl FnMut(Event) -> Option<T>) -> T {
    let found = async {
        loop {
            if let Some(found) = is_it(events.next().await) {
                return found;
            }
        }
    };
    timeout(SOON, found).await.unwrap()
}

/// Waits until the others are like this.
async fn others(call: &Call, events: &mut Events, are: impl Fn(&[Person]) -> bool) {
    if !are(&call.others()) {
        until(events, |_| are(&call.others()).then_some(())).await;
    }
}

async fn start(call: &Call, about: &Showing) -> JoinHandle<()> {
    tokio::spawn(send(call.speak(VOICE).await.unwrap(), call.show_screen(about).await.unwrap()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_lies_doesnt_hear_it() {
    let server = Server::start();
    let key = std::array::from_fn(|at| at as u8);
    let (port, lies) = liar(server.1);
    let about =
        Showing { width: SIZE.0, height: SIZE.1, per_second: 20, bits_per_second: 1_500_000 };

    let (one, mut ours) = server.join_through(port, "one", Some(&key)).await;
    let sending = start(&one, &about).await;
    assert!(lies.load(Ordering::Relaxed) >= 2, "it told the truth");
    // Who listens as the server could, without a key.
    let (spy, mut events) = server.join("spy", None).await;
    let heard = tone_in(&mut events).await.unwrap();
    assert!(heard < 0.3, "{heard} of what the server hears is the voice");

    // And without a key nobody's heard: it could be the server.
    let playing = start(&spy, &about).await;
    let from = until(&mut ours, |event| match event {
        Event::NotEncrypted { from } => Some(from),
        Event::Sound { .. } | Event::Pictures { .. } => panic!("it's played"),
        _ => None,
    });
    assert_eq!(from.await, "spy");

    // Without encryption at all, as in a guild, the tone is what's heard: so it would have been.
    let (guest, mut events) = server.join("guest", None).await;
    let mut most = 0f32;
    for _ in 0..2 {
        most = most.max(tone_in(&mut events).await.unwrap_or(0.));
    }
    assert!(most > 0.9, "{most}");
    for sending in [sending, playing] {
        sending.abort();
    }
    for call in [one, spy, guest] {
        call.leave().await.unwrap();
    }
}

/// A camera's pictures, plain ones, until it's dropped.
async fn film(camera: Shown) {
    let mut every = interval(Duration::from_millis(50));
    let (width, height) = (Showing::CAMERA.width as usize, Showing::CAMERA.height as usize);
    let (brightness, colour) =
        (vec![COLOUR[0]; width * height], COLOUR[1..].repeat(width * height / 4));
    loop {
        every.tick().await;
        camera.send((width as u32, height as u32), (&brightness, width), (&colour, width));
    }
}

/// Pictures are this high, at last: the server starts with a smaller one.
async fn are_high(pictures: &mut voicaw_call::Pictures, height: u32) {
    let mut last = 0;
    let wait = async {
        while last != height {
            last = pictures.next().await.unwrap().height();
        }
    };
    let is_so = timeout(SOON, wait).await.is_ok();
    assert!(is_so, "{last} high instead of {height}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_is_there_and_what_they_send() {
    let server = Server::start();
    let (one, mut ours) = server.join("one", None).await;
    assert_eq!((one.own_id().as_str(), one.others().len()), ("one", 0));
    assert_eq!(one.allowed(), Allowed { voice: true, camera: true, screen: true });

    let (two, mut events) = server.join("two", None).await;
    until(&mut ours, |event| matches!(event, Event::Joined).then_some(())).await;
    let nothing = Person {
        id: "one".into(),
        name: "one's name".into(),
        is_muted: true,
        camera: Camera::Off,
        shares_screen: false,
        watches: None,
    };
    assert_eq!(two.others(), [nothing]);

    let voice = one.speak(VOICE).await.unwrap();
    let mut sound = until(&mut events, |event| match event {
        Event::Sound { what: What::Voice, sound, .. } => Some(sound),
        _ => None,
    })
    .await;
    assert!(!two.others()[0].is_muted);
    // It says who's talking.
    let mut talks = Speaking::default();
    let mut hears = async |is_wanted: bool| {
        let wait = async {
            loop {
                let frame = sound.next().await.unwrap();
                let frame: Vec<_> = frame.iter().map(|it| f32::from(*it) / 32768.).collect();
                if talks.hears(&frame) == is_wanted {
                    return;
                }
            }
        };
        let is_so = timeout(SOON, wait).await.is_ok();
        assert!(is_so, "talking isn't {is_wanted}");
    };
    let voice = Arc::new(voice);
    let speaking = tokio::spawn({
        let voice = voice.clone();
        async move {
            let mut every = interval(Duration::from_millis(10));
            let mut sent = 0;
            loop {
                every.tick().await;
                voice.send(&std::array::from_fn(|at| {
                    0.3 * ((sent * FRAME + at) as f32 * 440. / RATE as f32 * TAU).sin()
                }));
                sent += 1;
            }
        }
    });
    hears(true).await;
    voice.mute(true);
    others(&two, &mut events, |all| all[0].is_muted).await;
    hears(false).await;
    voice.mute(false);
    others(&two, &mut events, |all| !all[0].is_muted).await;
    hears(true).await;
    speaking.abort();

    // A camera is only sent to us once we ask for it, and no larger than it's shown.
    let filming = tokio::spawn(film(one.show_camera(&Showing::CAMERA).await.unwrap()));
    others(&two, &mut events, |all| all[0].camera == Camera::On).await;
    let nobody_asked = async {
        loop {
            if let Event::Pictures { .. } = events.next().await {
                return;
            }
        }
    };
    assert!(timeout(Duration::from_secs(1), nobody_asked).await.is_err(), "it came unasked");
    two.watch("one", What::Camera, Some(Size::Fill(300, 170)));
    let filmed = |event| match event {
        Event::Pictures { what: What::Camera, pictures, .. } => Some(pictures),
        _ => None,
    };
    let mut pictures = until(&mut events, filmed).await;
    are_high(&mut pictures, 180).await;
    // What's asked for is asked of the server with what happens next, and at once if it's ours.
    two.watch("one", What::Camera, Some(Size::Full));
    are_high(&mut pictures, 720).await;
    two.watch("one", What::Camera, Some(Size::Least));
    are_high(&mut pictures, 180).await;
    two.watch("one", What::Camera, None);
    let over = async { while pictures.next().await.is_some() {} };
    timeout(SOON, over).await.expect("it still comes");
    filming.abort();
    one.stop(What::Camera).await.unwrap();
    others(&two, &mut events, |all| all[0].camera == Camera::Off).await;

    // The same person with something else.
    // And their voice is over when they are.
    let (_again, _events) = server.join("one", None).await;
    let why = |event| if let Event::Over(why) = event { Some(why) } else { None };
    assert_eq!(until(&mut ours, why).await, Ended::Elsewhere);
    until(&mut events, |_| two.others()[..].iter().all(|it| it.is_muted).then_some(())).await;
    let over = async { while sound.next().await.is_some() {} };
    let heard = async {
        tokio::select! { () = over => (), _ = until(&mut events, |_| None::<()>) => () }
    };
    timeout(SOON, heard).await.expect("it's still heard");
    two.leave().await.unwrap();
    assert_eq!(until(&mut events, why).await, Ended::Left);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_comes_back_as_it_was() {
    let mut server = Server::start();
    let key = [3; 32];
    let (one, mut ours) = server.join("one", Some(&key)).await;
    let (two, mut events) = server.join("two", Some(&key)).await;
    let voice = one.speak(VOICE).await.unwrap();
    voice.mute(true);
    two.watch("one", What::Camera, Some(Size::Full));
    let filming = tokio::spawn(film(one.show_camera(&Showing::CAMERA).await.unwrap()));
    let filmed = |event| matches!(event, Event::Pictures { what: What::Camera, .. }).then_some(());
    until(&mut events, filmed).await;

    server.start_again();
    let mut said = Vec::new();
    for events in [&mut ours, &mut events] {
        until(events, |event| {
            said.push(match event {
                Event::Joined => "joined",
                Event::Left => "left",
                Event::Reconnecting => "lost",
                Event::Reconnected => return Some(()),
                Event::Over(why) => panic!("it ended: {why:?}"),
                _ => return None,
            });
            None
        })
        .await;
    }
    // Nobody has come or gone.
    assert_eq!(said, ["lost"; 2]);
    others(&two, &mut events, |all| {
        all.first().is_some_and(|it| it.camera == Camera::On && it.is_muted)
    })
    .await;
    // It isn't asked for again.
    until(&mut events, filmed).await;
    filming.abort();
}
