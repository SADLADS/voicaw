//! The player, with speakers that only write down what they're given and a window that only looks.

#![allow(clippy::unwrap_used)]

use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use voicaw_video::{Failed, Picture, Player, Size, Speakers, Status, Video};

const DELAY: Duration = Duration::from_millis(30);

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name)).unwrap()
}

fn ms(time: u64) -> Duration {
    Duration::from_millis(time)
}

/// A file that can be slow, or fail.
#[derive(Clone, Default)]
struct Trouble {
    wait: Arc<AtomicU64>,
    fails: Arc<AtomicBool>,
}

struct Download(Cursor<Vec<u8>>, Trouble);

impl Read for Download {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        thread::sleep(ms(self.1.wait.load(SeqCst)));
        if self.1.fails.load(SeqCst) {
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        // A little at a time, so that it isn't all read at once.
        let length = into.len().min(2048);
        self.0.read(&mut into[..length])
    }
}

impl Seek for Download {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

/// Asks for 10 ms of sound every 10 ms, and writes down when there was some.
#[derive(Clone, Default)]
struct Desk {
    /// When each would be heard, and how loud its loudest is.
    heard: Arc<Mutex<Vec<(Instant, f32)>>>,
    unplugged: Arc<AtomicBool>,
}

impl Desk {
    fn speakers(&self) -> Speakers {
        let desk = self.clone();
        Box::new(move |mut fill| {
            if desk.unplugged.load(SeqCst) {
                return None;
            }
            let open = Arc::new(());
            let (still, desk) = (Arc::downgrade(&open), desk.clone());
            thread::spawn(move || {
                let mut next = Instant::now();
                while Weak::upgrade(&still).is_some() && !desk.unplugged.load(SeqCst) {
                    let mut samples = [[0.; 2]; 480];
                    fill(&mut samples, DELAY);
                    let loudest = samples.iter().map(|sample| sample[0].abs()).fold(0., f32::max);
                    desk.heard.lock().unwrap().push((Instant::now() + DELAY, loudest));
                    next += ms(10);
                    thread::sleep(next.saturating_duration_since(Instant::now()));
                }
            });
            Some(Box::new(open))
        })
    }

    /// The first loud one after this.
    fn tone(&self, after: Instant) -> Option<Instant> {
        let heard = self.heard.lock().unwrap();
        heard.iter().find(|(at, loud)| *at > after && *loud > 0.2).map(|(at, _)| *at)
    }

    fn silent_since(&self, since: Instant) -> bool {
        self.heard.lock().unwrap().iter().all(|(at, loud)| *at < since || *loud == 0.)
    }
}

fn player(name: &str, desk: &Desk, trouble: &Trouble) -> Player {
    playing(sample(name), desk, trouble)
}

fn playing(file: Vec<u8>, desk: &Desk, trouble: &Trouble) -> Player {
    let trouble = trouble.clone();
    let open = move |card| {
        let file = Download(Cursor::new(file.clone()), trouble.clone());
        Video::open(Path::new(env!("CARGO_BIN_EXE_voicaw-decoder")), file, card)
    };
    Player::new(open, desk.speakers(), || {}).unwrap()
}

fn number(picture: &Picture) -> usize {
    let at = (picture.size.height * 5 / 8 * picture.size.width + picture.size.width * 5 / 8) * 4;
    (usize::from(picture.pixels[at as usize]) + 4) / 8 - 1
}

/// Looks every few milliseconds, as a window does, until it's so.
fn look(player: &Player, mut until: impl FnMut(&Status) -> bool) -> Vec<(Instant, usize)> {
    let started = Instant::now();
    let mut seen = Vec::new();
    while !until(&player.status()) {
        assert!(started.elapsed() < Duration::from_secs(10), "{:?}, saw {seen:?}", player.status());
        let now = Instant::now();
        seen.extend(player.picture(now).map(|picture| (now, number(&picture))));
        thread::sleep(ms(4));
    }
    seen
}

fn first_picture(player: &Player) -> usize {
    let started = Instant::now();
    loop {
        if let Some(picture) = player.picture(Instant::now()) {
            return number(&picture);
        }
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", player.status());
        thread::sleep(ms(2));
    }
}

/// How far each was from its time, in milliseconds, going by the last: starting takes the moment it takes.
fn off(seen: &[(Instant, usize)]) -> Vec<i64> {
    let (last, number) = *seen.last().unwrap();
    let times =
        seen.iter().map(|(at, n)| (last - *at).as_secs_f64() * 1000. - (number - n) as f64 * 40.);
    times.map(|off| off as i64).collect()
}

#[test]
fn sound_and_picture_together() {
    let desk = Desk::default();
    let player = player("h264.mp4", &desk, &Trouble::default());
    player.play();
    for _ in 0..2 {
        let began = Instant::now();
        let seen = look(&player, |status| status.ended);
        let numbers: Vec<_> = seen.iter().map(|(_, number)| *number).collect();
        // One may be missed when the computer's busy.
        assert!(numbers.is_sorted() && numbers.len() >= 28 && numbers[0] == 0, "{numbers:?}");
        let steady = off(&seen[5..]);
        assert!(steady.iter().all(|off| off.abs() < 25), "{steady:?}");
        // The tone's at 500 ms, picture 13 at 520.
        let tone = desk.tone(began).unwrap();
        let (at, number) = seen.iter().find(|(_, number)| *number >= 13).unwrap();
        let apart = (*at - tone).as_secs_f64() * 1000. - (number * 40 - 500) as f64;
        assert!(apart.abs() < 30., "{apart} ms apart");
        let status = player.status();
        assert!(!status.playing && !status.waiting && status.at >= ms(1150), "{status:?}");
        // Then again from the start.
        player.play();
    }
}

#[test]
fn stays_where_it_s_paused() {
    let desk = Desk::default();
    let player = player("h264.mp4", &desk, &Trouble::default());
    assert_eq!(first_picture(&player), 0);
    for (to, wanted) in [(900, 22), (190, 4), (5000, 29), (0, 0)] {
        player.seek(ms(to));
        assert_eq!(first_picture(&player), wanted);
        assert_eq!(player.status().at, ms(to).min(player.status().about.unwrap().length.unwrap()));
    }
    // Dragging: only the last matters.
    for to in 0..100 {
        player.seek(ms(to * 7));
        thread::sleep(ms(1));
    }
    thread::sleep(ms(300));
    let mut last = 0;
    while let Some(picture) = player.picture(Instant::now()) {
        last = number(&picture);
    }
    assert_eq!(last, 17);

    player.play();
    let seen = look(&player, |status| status.at > ms(900));
    assert!(seen.iter().all(|(_, number)| (17..24).contains(number)), "{seen:?}");
    player.pause();
    let paused = Instant::now() + DELAY + ms(15);
    let at = player.status().at;
    thread::sleep(ms(200));
    assert_eq!(player.status().at, at);
    assert!(desk.silent_since(paused));
    player.play();
    look(&player, |status| status.ended);
    assert!(desk.tone(paused).is_some());
}

#[test]
fn plays_without_speakers_and_finds_them_again() {
    let desk = Desk::default();
    desk.unplugged.store(true, SeqCst);
    let player = player("h264.mp4", &desk, &Trouble::default());
    player.play();
    let seen = look(&player, |status| status.ended);
    assert!(seen.len() >= 28 && off(&seen[3..]).iter().all(|off| off.abs() < 25), "{seen:?}");
    // Unplugged halfway, and other ones found.
    desk.unplugged.store(false, SeqCst);
    thread::sleep(Duration::from_secs(1));
    player.play();
    look(&player, |status| status.at > ms(300) && status.at < ms(800));
    desk.unplugged.store(true, SeqCst);
    let gone = Instant::now() + DELAY;
    thread::sleep(ms(30));
    desk.unplugged.store(false, SeqCst);
    let seen = look(&player, |status| status.ended);
    assert!(seen.last().unwrap().1 == 29, "{seen:?}");
    assert!(desk.tone(gone).is_some());
}

/// 3 s, loud all the way: read in three parts.
fn long_sound() -> Vec<u8> {
    let numbers =
        |numbers: &[u32]| numbers.iter().flat_map(|it| it.to_le_bytes()).collect::<Vec<_>>();
    let samples = (0..3 * 2 * 48_000)
        .flat_map(|n: i32| (((n / 100) % 2 * 2 - 1) as i16 * 9000).to_le_bytes());
    let samples: Vec<u8> = samples.collect();
    let length = samples.len() as u32;
    let mut file = b"RIFF".to_vec();
    file.extend(numbers(&[length + 36]));
    file.extend(b"WAVEfmt ");
    file.extend(numbers(&[16, 1 | 2 << 16, 48_000, 48_000 * 4, 4 | 16 << 16]));
    file.extend(b"data");
    file.extend(numbers(&[length]));
    file.extend(samples);
    file
}

#[test]
fn waits_for_a_slow_download_and_tries_a_failed_one_again() {
    let (desk, trouble) = (Desk::default(), Trouble::default());
    let player = playing(long_sound(), &desk, &trouble);
    // Its parts, 1.4 s each, come more slowly than they're played.
    trouble.wait.store(14, SeqCst);
    let began = Instant::now();
    player.play();
    let (mut waited, mut last) = (0, Duration::ZERO);
    look(&player, |status| {
        waited += usize::from(status.waiting && status.at > ms(100));
        // It never goes back, but for the moment the speakers take.
        assert!(status.at + DELAY >= last, "{last:?}, then {:?}", status.at);
        last = status.at;
        status.ended
    });
    assert!(waited > 20, "{waited}");
    assert!(began.elapsed() > ms(4500), "{:?}", began.elapsed());

    trouble.wait.store(0, SeqCst);
    trouble.fails.store(true, SeqCst);
    player.seek(ms(1500));
    player.play();
    look(&player, |status| status.failed.is_some());
    let status = player.status();
    assert!(status.failed == Some(Failed::Stopped) && !status.playing, "{status:?}");
    trouble.fails.store(false, SeqCst);
    let again = Instant::now();
    player.play();
    look(&player, |status| status.ended);
    assert!((ms(1400)..ms(2200)).contains(&again.elapsed()), "{:?}", again.elapsed());
}

#[test]
fn plays_faster_with_its_sound() {
    let desk = Desk::default();
    let player = player("h264.mp4", &desk, &Trouble::default());
    player.set_speed(2.);
    let began = Instant::now();
    player.play();
    let seen = look(&player, |status| status.ended);
    let played = began.elapsed();
    assert!((ms(550)..ms(1000)).contains(&played), "{played:?}");
    // The tone's at 500 ms, picture 13 at 520: half as far apart.
    let tone = desk.tone(began).unwrap();
    let (at, number) = seen.iter().find(|(_, number)| *number >= 13).unwrap();
    let apart = (*at - tone).as_secs_f64() * 1000. - (number * 40 - 500) as f64 / 2.;
    assert!(apart.abs() < 30., "{apart} ms apart");

    // Changed on the way: 1 s as it is, then 2 s in one and a third.
    let long = playing(long_sound(), &desk, &Trouble::default());
    let began = Instant::now();
    long.play();
    look(&long, |status| status.at >= ms(1000));
    long.set_speed(1.5);
    look(&long, |status| status.ended);
    let played = began.elapsed();
    assert!((ms(2250)..ms(2800)).contains(&played), "{played:?}");
}

#[test]
fn plays_sound_alone_and_refuses_the_rest() {
    let desk = Desk::default();
    let sound = player("sound.ogg", &desk, &Trouble::default());
    let began = Instant::now();
    sound.play();
    assert!(look(&sound, |status| status.ended).is_empty());
    let played = began.elapsed();
    assert!((ms(1150)..ms(1500)).contains(&played), "{played:?}");
    assert!(desk.tone(began).is_some());

    let not = player("make.sh", &desk, &Trouble::default());
    not.play();
    look(&not, |status| status.failed == Some(Failed::Unreadable));
    not.play();
    thread::sleep(ms(50));
    assert_eq!(not.status().failed, Some(Failed::Unreadable));
}

#[test]
fn as_big_as_it_s_shown() {
    let player = player("big-h264.mp4", &Desk::default(), &Trouble::default());
    player.fit(Size { width: 320, height: 320 });
    let size = |player: &Player| loop {
        if let Some(picture) = player.picture(Instant::now()) {
            break (picture.size.width, number(&picture));
        }
        thread::sleep(ms(2));
    };
    assert_eq!(size(&player), (320, 0));
    player.seek(ms(500));
    assert_eq!(size(&player), (320, 12));
    // Paused, the same picture is made again.
    player.fit(Size { width: 960, height: 960 });
    assert_eq!(size(&player), (960, 12));
    // Already as big as it is.
    player.fit(Size { width: 1280, height: 5000 });
    assert_eq!(size(&player), (1280, 12));
    player.fit(Size { width: 5000, height: 5000 });
    thread::sleep(ms(200));
    assert!(player.picture(Instant::now()).is_none());
}
