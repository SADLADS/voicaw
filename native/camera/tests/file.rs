//! On Windows, where the computers this runs on have no camera: a file with pictures instead of one, which goes the same
//! way from there.
#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::sync::mpsc::channel;

use voicaw_camera::{Error, Filming, Seen, cameras, film_file};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
const COUNT: u32 = 12;
/// Brightness, blue, red.
const COLOUR: [u8; 3] = [81, 90, 240];

fn part(name: &[u8; 4], of: &[u8]) -> Vec<u8> {
    [name, &(of.len() as u32).to_le_bytes()[..], of].concat()
}

fn numbers(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|it| it.to_le_bytes()).collect()
}

/// An AVI file, each picture as cameras send them: YUY2.
fn file() -> Vec<u8> {
    let [bright, blue, red] = COLOUR;
    let picture = [bright, blue, bright, red].repeat((WIDTH * HEIGHT / 2) as usize);
    let size = picture.len() as u32;
    let kind = u32::from_le_bytes(*b"YUY2");
    let about =
        numbers(&[33_333, size * 30, 0, 0x10, COUNT, 0, 1, size, WIDTH, HEIGHT, 0, 0, 0, 0]);
    let stream = [
        b"vids".to_vec(),
        numbers(&[kind, 0, 0, 0, 1, 30, 0, COUNT, size, u32::MAX, 0, 0, WIDTH | HEIGHT << 16]),
    ];
    let how = numbers(&[40, WIDTH, HEIGHT, 1 | 16 << 16, kind, size, 0, 0, 0, 0]);
    let streams = [&b"strl"[..], &part(b"strh", &stream.concat()), &part(b"strf", &how)].concat();
    let head = [&b"hdrl"[..], &part(b"avih", &about), &part(b"LIST", &streams)].concat();
    let pictures = part(b"00db", &picture).repeat(COUNT as usize);
    let places = (0..COUNT)
        .flat_map(|at| [b"00db".to_vec(), numbers(&[0x10, 4 + at * (size + 8), size])].concat());
    let whole = [
        &b"AVI "[..],
        &part(b"LIST", &head),
        &part(b"LIST", &[&b"movi"[..], &pictures].concat()),
        &part(b"idx1", &places.collect::<Vec<_>>()),
    ];
    part(b"RIFF", &whole.concat())
}

#[test]
fn its_pictures_come_as_a_call_sends_them() {
    let path = std::env::temp_dir().join(format!("voicaw-camera-{}.avi", std::process::id()));
    std::fs::write(&path, file()).unwrap();
    let (say, said) = channel();
    let filming = film_file(&path, move |seen| {
        let _ = say.send(match seen {
            Seen::Lost => None,
            Seen::Picture(it) => {
                assert_eq!(it.size, (WIDTH, HEIGHT));
                let middle = it.row * HEIGHT as usize / 2 + it.row / 2;
                let colour = it.row * HEIGHT as usize / 4 + it.row / 2;
                Some([it.brightness[middle], it.colour[colour], it.colour[colour + 1]])
            }
        });
    });
    let filming = filming.unwrap();
    let all: Vec<_> = said.iter().collect();
    drop(filming);
    let _ = std::fs::remove_file(&path);
    // The last says that it's over.
    assert_eq!(all.last(), Some(&None));
    assert_eq!(all.len() as u32, COUNT + 1);
    for got in all.iter().flatten() {
        assert!(got.iter().zip(COLOUR).all(|(is, was)| is.abs_diff(was) < 3), "{got:?}");
    }
}

#[test]
fn without_one_its_said() {
    if cameras().is_empty() {
        let filming = Filming::start(None, |_| {});
        assert_eq!(filming.err(), Some(Error::NoCamera));
    }
}
