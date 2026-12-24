//! The microphone and speakers for real, for `compare/sound.py`: plays a recording, writes down what a
//! call would send, and says on standard output what happens. `room devices` only lists them.
#![allow(clippy::print_stdout)]

use std::fs;
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use voicaw_sound::{
    ALWAYS_OPEN_DB, Heard, Microphone, Noise, Opens, Playing, Settings, Sound, Speakers,
};

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let option = |name: &str| {
        arguments.iter().find_map(|argument| argument.strip_prefix(name)?.strip_prefix('='))
    };
    let sound = Sound::default();
    if arguments.first().is_some_and(|first| first == "devices") {
        println!("{:#?}", sound.devices()?);
        return Ok(());
    }
    let (Some(plays), Some(sent), Some(seconds)) =
        (option("play"), option("sent"), option("seconds"))
    else {
        bail!(
            "room play=<f32 mono file> sent=<file> seconds=<n> [echo=off] [noise=strong|standard|off] [mic=<id>] [speakers=<id>]"
        );
    };
    let settings = Settings {
        echo_cancelling: option("echo") != Some("off"),
        automatic_gain: false,
        noise: match option("noise") {
            Some("strong") => Noise::Strong,
            Some("standard") => Noise::Standard,
            _ => Noise::Off,
        },
        gate: Opens::From(ALWAYS_OPEN_DB),
        ..Settings::default()
    };

    let recording: Vec<f32> = fs::read(plays)
        .context("play")?
        .as_chunks()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect();
    let position = Arc::new(AtomicUsize::new(0));
    let playing = Playing::default();
    let speakers = Speakers::open(&sound, option("speakers"), &playing, {
        let position = position.clone();
        move |samples, _| {
            let from = position.fetch_add(samples.len(), Ordering::Relaxed);
            for (sample, played) in samples.iter_mut().zip(recording.iter().skip(from)) {
                *sample = [*played; 2];
            }
        }
    })?;

    let file = Arc::new(Mutex::new(BufWriter::new(fs::File::create(sent)?)));
    let frames = Arc::new(AtomicUsize::new(0));
    let microphone = Microphone::open(&sound, option("mic"), settings, &playing, {
        let (file, frames) = (file.clone(), frames.clone());
        move |heard| match heard {
            Heard::Frame(frame, _) => {
                if frames.fetch_add(1, Ordering::Relaxed) == 0 {
                    println!("played {} before the first frame", position.load(Ordering::Relaxed));
                }
                if let Ok(mut file) = file.lock() {
                    frame.iter().for_each(|sample| _ = file.write_all(&sample.to_le_bytes()));
                }
            }
            Heard::Lost => println!("lost"),
        }
    })?;
    println!("open");
    std::thread::sleep(Duration::from_secs_f32(seconds.parse()?));
    let before = frames.load(Ordering::Relaxed);
    drop(microphone);
    let after = frames.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(200));
    println!("frames {before}, {} after it was off", frames.load(Ordering::Relaxed) - after);
    drop(speakers);
    Ok(())
}
