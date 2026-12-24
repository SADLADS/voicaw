//! Real sound on real Windows, with speakers but nobody listening (GitHub's: windows/sound-card.ps1). What one
//! program plays, and what all but ours do, heard by copies of this test.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::f32::consts::TAU;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use voicaw_sound::{
    Error, Heard, Microphone, Others, Playing, RATE, Settings, Sound, Speakers, Whose,
};

const SECOND: Duration = Duration::from_secs(1);

/// Another copy of this program, doing only `what`.
fn copy(what: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", what, "--ignored", "--nocapture"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

fn tone(played: Arc<AtomicUsize>) -> Speakers {
    Speakers::open(&Sound::default(), None, &Playing::default(), move |samples, delay| {
        assert!(delay < SECOND);
        let from = played.fetch_add(samples.len(), Ordering::Relaxed);
        for (at, sample) in samples.iter_mut().enumerate() {
            let turns = ((from + at) % RATE as usize) as f32 * 440. / RATE as f32;
            *sample = [0.3 * (turns * TAU).sin(); 2];
        }
    })
    .unwrap()
}

/// Two seconds of it, after half a second to get going: how loud (in dB), and how many seconds' worth came.
fn heard(whose: Whose) -> (f32, f32) {
    let samples = Arc::new(Mutex::new(Vec::new()));
    let kept = samples.clone();
    let others =
        Others::hear(whose, move |heard| kept.lock().unwrap().extend_from_slice(heard)).unwrap();
    sleep(SECOND / 2);
    samples.lock().unwrap().clear();
    let from = Instant::now();
    sleep(2 * SECOND);
    let (samples, time) = (std::mem::take(&mut *samples.lock().unwrap()), from.elapsed());
    drop(others);
    let power: f32 =
        samples.iter().map(|[left, _]| left * left).sum::<f32>() / samples.len() as f32;
    (10. * (power + 1e-12).log10(), samples.len() as f32 / RATE as f32 / time.as_secs_f32())
}

#[test]
#[ignore = "only started by the others, to be listened to"]
fn plays() {
    let _speakers = tone(Arc::default());
    sleep(8 * SECOND);
}

#[test]
#[ignore = "only started by the others, to listen to them"]
fn listens() {
    let (loud, time) = heard(Whose::AllButOurs);
    println!("heard {loud} {time}");
}

#[test]
fn hears_the_programs_it_should() {
    let sound = Sound::default();
    let devices = sound.devices().unwrap();
    println!("{devices:#?}");
    assert!(!devices.speakers.is_empty() && devices.default_speakers.is_some());

    // One program, and not the ones that are ours, which that one is.
    let mut player = copy("plays");
    sleep(SECOND);
    let (loud, time) = heard(Whose::Program(player.id()));
    let (ours, kept) = heard(Whose::AllButOurs);
    player.kill().unwrap();
    player.wait().unwrap();
    assert!(loud > -40. && (time - 1.).abs() < 0.05, "one program: {loud} dB, {time}");
    assert!(ours < -80. && (kept - 1.).abs() < 0.05, "ours: {ours} dB, {kept}");

    // To the copy, this one is another's.
    let played = Arc::new(AtomicUsize::new(0));
    let (speakers, from) = (tone(played.clone()), Instant::now());
    let said = copy("listens").wait_with_output().unwrap();
    let rate = played.load(Ordering::Relaxed) as f32 / from.elapsed().as_secs_f32();
    drop(speakers);
    let said = String::from_utf8(said.stdout).unwrap();
    let numbers = said.split("heard ").nth(1).unwrap().split_whitespace();
    let numbers: Vec<f32> = numbers.take(2).map(|number| number.parse().unwrap()).collect();
    assert!(numbers[0] > -40. && (numbers[1] - 1.).abs() < 0.05, "others: {numbers:?}");
    assert!((rate / RATE as f32 - 1.).abs() < 0.05, "played {rate} a second");
    let stopped = played.load(Ordering::Relaxed);
    sleep(SECOND / 5);
    assert_eq!(played.load(Ordering::Relaxed), stopped);

    if devices.microphones.is_empty() {
        let none =
            Microphone::open(&sound, None, Settings::default(), &Playing::default(), |_: Heard| {});
        assert!(matches!(none, Err(Error::NoDevice)), "{:?}", none.err());
    }
    // One that went away is the usual one.
    let gone =
        Speakers::open(&sound, Some("{0.0.0.00000000}.{gone}"), &Playing::default(), |_, _| {});
    assert!(gone.is_ok(), "{:?}", gone.err());
}
