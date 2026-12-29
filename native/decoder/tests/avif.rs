//! AVIF pictures, of `samples/make.sh`. What's expected is what Chromium shows (`compare/avif.mjs` asks it).

#![allow(clippy::unwrap_used)]

use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

use voicaw_video::{Drawing, Error, Frame, Size};

const DECODER: &str = env!("CARGO_BIN_EXE_voicaw-decoder");

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name)).unwrap()
}

fn open(file: Vec<u8>) -> Result<Drawing<Cursor<Vec<u8>>>, Error> {
    Drawing::open(Path::new(DECODER), Cursor::new(file))
}

/// The middles of its quarters: red, green, blue, yellow, or `-` where nothing's seen. Small if it's half seen.
fn quarters(frame: &Frame) -> String {
    let Size { width, height } = frame.size;
    let at = |x: u32, y: u32| {
        let at = (y * width + x) as usize * 4;
        let [red, green, blue, seen] = frame.pixels[at..at + 4].try_into().unwrap();
        let near = |a: u8, b: u8| a.abs_diff(b) < 8;
        let is =
            |shade: [u8; 3]| near(red, shade[0]) && near(green, shade[1]) && near(blue, shade[2]);
        let name =
            [([255, 0, 0], 'R'), ([0, 200, 0], 'G'), ([0, 0, 255], 'B'), ([255, 255, 0], 'Y')]
                .into_iter()
                .find(|it| is(it.0))
                .map_or('?', |it| it.1);
        match seen {
            0..3 => '-',
            253.. => name,
            seen if near(seen, 128) => name.to_ascii_lowercase(),
            _ => '?',
        }
    };
    let (left, top) = (width / 4, height / 4);
    let places =
        [(left, top), (width - left, top), (left, height - top), (width - left, height - top)];
    places.into_iter().map(|(x, y)| at(x, y)).collect()
}

#[test]
fn every_kind_is_as_in_a_browser() {
    for (name, (width, height), expected) in [
        ("still", (160, 96), "RGGB"),
        ("clear", (160, 96), "R--B"),
        ("multiplied", (160, 96), "RggB"),
        ("turned", (96, 160), "RGGB"),
        ("right", (96, 160), "-RB-"),
        ("mirrored", (160, 96), "GRBG"),
        ("cut", (160, 96), "RGGB"),
        ("corner", (100, 60), "RRRR"),
        ("tiles", (512, 256), "R--B"),
    ] {
        let mut it = open(sample(&format!("{name}.avif"))).unwrap();
        assert_eq!((it.frames(), it.times()), (1, Some(1)), "{name}");
        let frame = it.frame().unwrap().unwrap();
        assert_eq!(
            (frame.size, frame.natural),
            (Size { width, height }, Size { width, height }),
            "{name}"
        );
        assert_eq!(quarters(&frame), expected, "{name}");
        assert!(it.frame().unwrap().is_none());
    }
}

#[test]
fn one_that_moves_begins_again() {
    let mut it = open(sample("moves.avif")).unwrap();
    assert_eq!((it.frames(), it.times()), (3, None));
    for _ in 0..3 {
        let frames: Vec<_> = std::iter::from_fn(|| it.frame().unwrap()).collect();
        let shown: Vec<_> = frames.iter().map(quarters).collect();
        assert_eq!(shown, ["R--B", "RYYB", "RggB"]);
        assert!(frames.iter().all(|it| it.lasts == Duration::from_millis(200)));
    }
    assert_eq!(open(sample("twice.avif")).unwrap().times(), Some(2));
}

#[test]
fn it_is_made_as_big_as_it_is_shown() {
    for (name, natural, size) in [
        ("clear", (160, 96), (50, 30)),
        ("right", (96, 160), (30, 50)),
        ("tiles", (512, 256), (512, 256)),
    ] {
        let mut it = open(sample(&format!("{name}.avif"))).unwrap();
        it.fit(Size { width: 50, height: 50 }).unwrap();
        let frame = it.frame().unwrap().unwrap();
        assert_eq!((frame.natural.width, frame.natural.height), natural, "{name}");
        assert_eq!((frame.size.width, frame.size.height), size, "{name}");
    }
}

#[test]
fn what_is_damaged_or_no_picture_is_none() {
    assert!(matches!(open(Vec::new()), Err(Error::Unreadable)));
    assert!(matches!(open(sample("av1.webm")), Err(Error::Unreadable)));
    // Its AV1 is nonsense.
    let mut file = sample("still.avif");
    let end = file.len();
    file[end - 80..].fill(0xff);
    let frame = open(file).and_then(|mut it| it.frame());
    assert!(matches!(frame, Err(Error::Unreadable)), "{frame:?}");
}
