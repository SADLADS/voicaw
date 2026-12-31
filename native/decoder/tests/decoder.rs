//! The decoder at work, on the files of `samples/make.sh`, which says what's in them.

#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use voicaw_video::{Error, Files, Picture, Pieces, Size, Sound, Video};

const DECODER: &str = env!("CARGO_BIN_EXE_voicaw-decoder");

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name)).unwrap()
}

fn open(name: &str, graphics_card: bool) -> Video<Cursor<Vec<u8>>> {
    Video::open(Path::new(DECODER), Cursor::new(sample(name)), graphics_card).unwrap()
}

struct Shown(Picture);

impl Shown {
    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let at = (y * self.0.size.width + x) as usize * 4;
        self.0.pixels[at..at + 3].try_into().unwrap()
    }

    fn is_red(&self, x: u32, y: u32) -> bool {
        let [blue, green, red] = self.pixel(x, y);
        red > 230 && green < 30 && blue < 30
    }

    /// Which picture it is, from the middle's brightness.
    fn number(&self) -> usize {
        let [blue, green, red] = self.pixel(self.0.size.width * 5 / 8, self.0.size.height * 5 / 8);
        assert!(blue.abs_diff(green) < 6 && green.abs_diff(red) < 6, "{blue} {green} {red}");
        (usize::from(green) + 4) / 8 - 1
    }
}

/// All that's left: the pictures, and the sound with when it starts.
fn rest(video: &mut Video<impl Read + Seek>) -> (Vec<Shown>, Option<Duration>, Vec<[f32; 2]>) {
    let pictures =
        std::iter::from_fn(|| video.picture(Duration::ZERO).unwrap()).map(Shown).collect();
    let (mut start, mut sound) = (None, Vec::new());
    while let Some(Sound { at, samples }) = video.sound().unwrap() {
        start.get_or_insert(at);
        sound.extend(samples);
    }
    (pictures, start, sound)
}

fn numbers(pictures: &[Shown]) -> Vec<usize> {
    pictures.iter().map(Shown::number).collect()
}

/// When the tone begins, in seconds.
fn tone(start: Option<Duration>, sound: &[[f32; 2]]) -> f64 {
    let quiet = sound.iter().position(|sample| sample[0].abs() > 0.1 && sample[1].abs() > 0.1);
    start.unwrap().as_secs_f64() + quiet.unwrap() as f64 / 48_000.
}

const VIDEOS: [&str; 6] =
    ["h264.mp4", "hevc.mp4", "vp8.webm", "vp9.webm", "av1.webm", "fragmented.mp4"];

#[test]
fn plays_every_kind_of_video() {
    for name in VIDEOS {
        let mut video = open(name, false);
        let about = *video.about();
        assert_eq!(about.picture, Some(Size { width: 320, height: 180 }), "{name}");
        assert!(about.sound, "{name}");
        let length = about.length.map(|length| length.as_secs_f64());
        assert!(
            name == "fragmented.mp4" || (1.15..1.3).contains(&length.unwrap()),
            "{name} {length:?}"
        );
        let (pictures, start, sound) = rest(&mut video);
        assert_eq!(numbers(&pictures), (0..30).collect::<Vec<_>>(), "{name}");
        for (i, picture) in pictures.iter().enumerate() {
            let late = picture.0.at.as_secs_f64() - i as f64 / 25.;
            assert!(late.abs() < 0.004, "{name}, picture {i}: {late}");
            assert!(picture.is_red(40, 20) && !picture.is_red(90, 20) && !picture.is_red(40, 50));
        }
        let tone = tone(start, &sound);
        assert!((tone - 0.5).abs() < 0.01, "{name}: the tone at {tone}");
        assert_eq!((video.picture(Duration::ZERO).unwrap(), video.sound().unwrap()), (None, None));
    }
}

#[test]
fn plays_every_kind_of_sound() {
    for kind in ["mp3", "flac", "wav", "ogg", "m4a", "cover.mp3"] {
        let mut video = open(&format!("sound.{kind}"), false);
        assert_eq!(video.about().picture, None, "{kind}");
        let (pictures, start, sound) = rest(&mut video);
        assert!(pictures.is_empty());
        let tone = tone(start, &sound);
        assert!((tone - 0.5).abs() < 0.01, "{kind}: the tone at {tone}");
        assert!((sound.len() as f64 / 48_000. - 1.2).abs() < 0.06, "{kind}: {}", sound.len());

        video.seek(Duration::from_millis(400)).unwrap();
        let (_, start, sound) = rest(&mut video);
        assert!((start.unwrap().as_secs_f64() - 0.4).abs() < 0.03, "{kind}: from {start:?}");
        let tone = self::tone(start, &sound);
        assert!((tone - 0.5).abs() < 0.03, "{kind}: then the tone at {tone}");
    }
}

#[test]
fn one_channel_is_as_loud_as_two() {
    for channels in [1, 2] {
        // A tenth of a second, always this loud.
        let file = wav(channels, vec![i16::MAX / 2; 4800 * usize::from(channels)]);
        let file = Cursor::new(file);
        let (_, _, sound) = rest(&mut Video::open(Path::new(DECODER), file, false).unwrap());
        assert_eq!(sound.len(), 4800);
        let is_half = |it: &f32| (it - 0.5).abs() < 0.001;
        assert!(sound.iter().flatten().all(is_half), "{channels}: {:?}", sound[2400]);
    }
}

#[test]
fn goes_to_any_time() {
    for name in VIDEOS {
        let mut video = open(name, false);
        // Backwards too, between two pictures, past the end, and where the whole ones are.
        for (to, first) in [(900, 22), (190, 4), (0, 0), (410, 10), (1190, 29), (5000, 29), (50, 1)]
        {
            video.seek(Duration::from_millis(to)).unwrap();
            let (pictures, start, sound) = rest(&mut video);
            assert_eq!(numbers(&pictures), (first..30).collect::<Vec<_>>(), "{name} from {to} ms");
            if to < 500 {
                assert!(
                    start.unwrap().as_secs_f64() * 1000. >= to as f64 - 0.1,
                    "{name}: {start:?}"
                );
                let tone = tone(start, &sound);
                assert!((tone - 0.5).abs() < 0.012, "{name} from {to} ms: the tone at {tone}");
            }
        }
        // In the middle of playing.
        video.seek(Duration::ZERO).unwrap();
        for _ in 0..5 {
            video.picture(Duration::ZERO).unwrap();
            video.sound().unwrap();
        }
        video.seek(Duration::from_millis(610)).unwrap();
        assert_eq!(rest(&mut video).0[0].number(), 15, "{name}");
    }
}

/// And which of them were asked for.
fn open_pieces(names: [&str; 3], from: u64) -> (Video<impl Read + Seek>, Rc<RefCell<Vec<usize>>>) {
    let asked = Rc::<RefCell<Vec<usize>>>::default();
    let (all, asks) = (names.map(|name| Arc::new(sample(name))), Rc::clone(&asked));
    let files = Files::new(move |piece: usize| {
        asks.borrow_mut().push(piece);
        Ok(Arc::clone(&all[piece]))
    });
    let ms = Duration::from_millis;
    let pieces = Pieces { starts: [0, 720, 1080].map(ms).into(), length: ms(1200) };
    let video = Video::open_pieces(Path::new(DECODER), files, pieces, ms(from), false).unwrap();
    (video, asked)
}

const PIECES: [&str; 3] = ["piece0.ts", "piece1.ts", "piece2.ts"];

#[test]
fn plays_one_in_pieces() {
    let (mut video, _) = open_pieces(PIECES, 0);
    assert_eq!(video.about().picture, Some(Size { width: 320, height: 180 }));
    assert_eq!(
        (video.about().sound, video.about().length),
        (true, Some(Duration::from_millis(1200)))
    );
    let (pictures, start, sound) = rest(&mut video);
    assert_eq!(numbers(&pictures), (0..30).collect::<Vec<_>>());
    for (i, picture) in pictures.iter().enumerate() {
        let late = picture.0.at.as_secs_f64() - i as f64 / 25.;
        assert!(late.abs() < 0.004, "picture {i}: {late}");
    }
    let tone = tone(start, &sound);
    assert!((tone - 0.5).abs() < 0.03, "the tone at {tone}");
}

#[test]
fn goes_to_any_time_in_pieces() {
    // The last piece's clock is another one, once it's opened by itself.
    for names in [PIECES, ["piece0.ts", "piece1.ts", "again.ts"]] {
        // Only what's from there on is fetched.
        let (mut video, asked) = open_pieces(names, 1130);
        assert_eq!(rest(&mut video).0[0].number(), 28);
        assert_eq!(*asked.borrow(), [2]);
        for (to, first) in [(610, 15), (190, 4), (0, 0), (1190, 29), (830, 20), (720, 18)] {
            video.seek(Duration::from_millis(to)).unwrap();
            let picture = Shown(video.picture(Duration::ZERO).unwrap().unwrap());
            assert_eq!(picture.number(), first, "{to} ms");
            let late = picture.0.at.as_secs_f64() - picture.number() as f64 / 25.;
            assert!(late.abs() < 0.004, "{to} ms: {late}");
        }
    }
}

#[test]
fn turns_what_a_phone_filmed() {
    // Which way each is turned, and so where the red corner went.
    for (name, x, y) in [("left.mov", 20, 280), ("right.mov", 160, 40)] {
        let mut video = open(name, false);
        let upright = Size { width: 180, height: 320 };
        assert_eq!(video.about().picture, Some(upright));
        let (pictures, ..) = rest(&mut video);
        assert_eq!(pictures[7].0.size, upright);
        assert_eq!(numbers(&pictures), (0..30).collect::<Vec<_>>());
        assert!(pictures[7].is_red(x, y), "{name}: {:?}", pictures[7].pixel(x, y));
        video.fit(Size { width: 90, height: 200 }).unwrap();
        video.seek(Duration::ZERO).unwrap();
        let (pictures, ..) = rest(&mut video);
        assert_eq!(pictures[0].0.size, Size { width: 90, height: 160 });
        assert!(pictures[0].is_red(x / 2, y / 2));
    }
}

#[test]
fn pixels_needn_t_be_square() {
    let mut video = open("narrow.mp4", false);
    assert_eq!(video.about().picture, Some(Size { width: 240, height: 180 }));
    let (pictures, ..) = rest(&mut video);
    assert_eq!(pictures[0].0.size, Size { width: 240, height: 180 });
    assert!(pictures[0].is_red(30, 20) && !pictures[0].is_red(70, 20));
}

#[test]
fn the_graphics_card_makes_no_difference() {
    // Here without one, and for the kind it can't do, it's the processor after all.
    for name in ["big-h264.mp4", "big-hevc.mp4", "big-vp9.webm", "big-av1.webm", "big-odd.mp4"] {
        for graphics_card in [false, true] {
            let mut video = open(name, graphics_card);
            video.fit(Size { width: 640, height: 640 }).unwrap();
            for (to, first) in [(0, 0), (700, 17)] {
                video.seek(Duration::from_millis(to)).unwrap();
                let (pictures, ..) = rest(&mut video);
                let all: Vec<_> = (first..30).collect();
                assert_eq!(numbers(&pictures), all, "{name} {graphics_card} from {to} ms");
                assert_eq!(pictures[0].0.size, Size { width: 640, height: 360 });
                assert!(pictures[0].is_red(80, 40));
            }
        }
    }
}

/// A file that's downloaded: what's read of it is counted, and from some place on it fails.
struct Download {
    file: Cursor<Vec<u8>>,
    read: Rc<Cell<u64>>,
    ends: u64,
}

impl Read for Download {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.file.position() >= self.ends {
            return Err(io::ErrorKind::ConnectionReset.into());
        }
        let read = self.file.read(into)?;
        self.read.set(self.read.get() + read as u64);
        Ok(read)
    }
}

impl Seek for Download {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

/// A file of these, 48,000 a second for each channel.
fn wav(channels: u16, samples: Vec<i16>) -> Vec<u8> {
    let samples: Vec<u8> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
    let mut file = Vec::new();
    file.extend(b"RIFF");
    file.extend((samples.len() as u32 + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    for number in [1, channels] {
        file.extend(number.to_le_bytes());
    }
    file.extend(48_000_u32.to_le_bytes());
    file.extend((48_000 * 2 * u32::from(channels)).to_le_bytes());
    for number in [2 * channels, 16] {
        file.extend(number.to_le_bytes());
    }
    file.extend(b"data");
    file.extend((samples.len() as u32).to_le_bytes());
    file.extend(samples);
    file
}

/// 100 s of sound, each sample saying which second it's in: 19 MB, so it's read in many parts.
fn long_sound() -> Vec<u8> {
    wav(2, (0..100_i16).flat_map(|second| vec![second * 100; 2 * 48_000]).collect())
}

fn second(sound: Option<Sound>) -> (Duration, f32) {
    let Sound { at, samples } = sound.unwrap();
    (at, samples[0][0] * 32_768. / 100.)
}

#[test]
fn reads_only_what_it_plays() {
    let file = long_sound();
    let read = Rc::new(Cell::new(0));
    let ends = file.len() as u64 * 9 / 10;
    let download = Download { file: Cursor::new(file), read: read.clone(), ends };
    let mut video = Video::open(Path::new(DECODER), download, false).unwrap();
    assert_eq!(video.about().length, Some(Duration::from_secs(100)));
    assert!(read.get() <= 256 << 10, "{} read to open it", read.get());
    for to in [70, 20, 85] {
        video.seek(Duration::from_secs(to)).unwrap();
        // Only the last counts.
        video.seek(Duration::from_secs(to + 1)).unwrap();
        for _ in 0..3 {
            let (at, second) = second(video.sound().unwrap());
            assert_eq!(at.as_secs(), to + 1);
            assert_eq!(second, at.as_secs() as f32);
        }
    }
    assert!(read.get() < 3 << 20, "{} read", read.get());
    // The download's fault, not the file's.
    video.seek(Duration::from_secs(95)).unwrap();
    assert!(matches!(video.sound(), Err(Error::File(_))));

    let download = Download { file: Cursor::new(long_sound()), read, ends: 0 };
    assert!(matches!(Video::open(Path::new(DECODER), download, false), Err(Error::File(_))));
}

#[test]
fn refuses_what_it_can_t_play() {
    let refused = |file: Vec<u8>| {
        let opened = Video::open(Path::new(DECODER), Cursor::new(file), false);
        assert!(
            matches!(opened, Err(Error::Unreadable)),
            "{:?}",
            opened.map(|video| *video.about())
        );
    };
    refused(Vec::new());
    refused(b"Not a video at all".repeat(10_000));
    // The index at the end is missing.
    let whole = sample("h264.mp4");
    refused(whole[..whole.len() / 2].to_vec());
}

#[test]
fn a_damaged_one_plays_on_or_ends() {
    // Never hangs, never says what isn't so: any answer but a wrong one.
    let whole = sample("h264.mp4");
    for from in (100..whole.len()).step_by(whole.len() / 40) {
        let mut damaged = whole.clone();
        damaged[from..].iter_mut().step_by(97).take(20).for_each(|byte| *byte ^= 0x5a);
        let started = Instant::now();
        if let Ok(mut video) = Video::open(Path::new(DECODER), Cursor::new(damaged), false) {
            while matches!(video.picture(Duration::ZERO), Ok(Some(_))) {}
            while matches!(video.sound(), Ok(Some(_))) {}
        }
        assert!(started.elapsed() < Duration::from_secs(5), "damaged from {from}");
    }
}

#[test]
fn can_be_stopped_from_elsewhere() {
    let mut video = open("h264.mp4", false);
    video.stopper().stop();
    assert!(matches!(video.picture(Duration::ZERO), Err(Error::Stopped(_))));
}

#[test]
fn hdr_fits_an_ordinary_screen() {
    let (pictures, ..) = rest(&mut open("hdr.webm", false));
    let grey: Vec<_> = (0..6).map(|n| pictures[0].pixel(n * 32 + 16, 32)[1]).collect();
    assert!(grey.is_sorted_by(|dark, bright| dark + 10 < *bright), "{grey:?}");
    // White isn't dim, and what's brighter still is.
    assert!(grey[0] == 0 && grey[4] > 160 && grey[5] < 230, "{grey:?}");
}

#[test]
fn leaves_out_what_s_late() {
    let mut video = open("h264.mp4", false);
    assert_eq!(Shown(video.picture(Duration::ZERO).unwrap().unwrap()).number(), 0);
    assert_eq!(Shown(video.picture(Duration::from_millis(200)).unwrap().unwrap()).number(), 5);
    // Not so many that nothing's shown any more.
    assert_eq!(Shown(video.picture(Duration::from_secs(9)).unwrap().unwrap()).number(), 16);
    // The sound's all there.
    let mut sound = 0;
    while let Some(piece) = video.sound().unwrap() {
        sound += piece.samples.len();
    }
    assert!(sound > 48_000);
}
