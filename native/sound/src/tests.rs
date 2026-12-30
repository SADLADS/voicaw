//! Against today's app (`vectors/sound.mjs`), and what it can't be asked.

use std::fs;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::{ALWAYS_OPEN_DB, Chain, FRAME, Frame, Noise, Opens, Settings, loudness};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/data/");

fn frames(name: &str) -> Vec<Frame> {
    let bytes =
        fs::read(format!("{DATA}sound-{name}.s16")).expect("run node native/vectors/sound.mjs");
    let samples: Vec<f32> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|sample| f32::from(i16::from_le_bytes(*sample)) / 32767.)
        .collect();
    samples.as_chunks::<FRAME>().0.to_vec()
}

fn only(noise: Noise, gate: Opens) -> Settings {
    Settings { echo_cancelling: false, automatic_gain: false, noise, gate, ..Settings::default() }
}

/// How far below the sound itself the difference is, in dB.
fn below(ours: &[Frame], todays: &[Frame]) -> f64 {
    let power = |of: &mut dyn Iterator<Item = f64>| of.map(|sample| sample * sample).sum::<f64>();
    let pairs = || {
        ours.as_flattened()
            .iter()
            .zip(todays.as_flattened())
            .map(|(a, b)| (f64::from(*a), f64::from(*b)))
    };
    10. * (power(&mut pairs().map(|(_, b)| b)) / power(&mut pairs().map(|(a, b)| a - b)).max(1e-30))
        .log10()
}

#[test]
fn sounds_as_todays() {
    let levels: serde_json::Value =
        serde_json::from_slice(&fs::read(format!("{DATA}sound.json")).expect("sound.json"))
            .expect("JSON");
    for (name, settings, at_least) in [
        ("standard", only(Noise::Standard, Opens::ForSpeech), 55.),
        ("strong", only(Noise::Strong, Opens::ForSpeech), 60.),
        ("off-loud", only(Noise::Off, Opens::From(-40.)), 75.),
    ] {
        let mut chain = Chain::new(settings);
        chain.wait_for_strong();
        let mut ours = frames("in");
        let heard: Vec<_> = ours.iter_mut().map(|frame| chain.process(frame)).collect();
        let same = below(&ours, &frames(name));
        assert!(same > at_least, "{name}: the difference is only {same:.0} dB below it");
        for (i, (ours, todays)) in
            heard.iter().zip(levels[name].as_array().expect("levels")).enumerate()
        {
            let db = todays[0].as_f64().expect("dB");
            // Where next to nothing's left of a sound, next to nothing is several dB.
            let near = match db {
                -45.0.. => 0.2,
                -70.0.. => 6.,
                _ => 100.,
            };
            assert!((ours.db - db).abs() < near, "{name} {i}: {} dB, not {db}", ours.db);
            assert_eq!(Some(ours.open), todays[1].as_bool(), "{name} {i}: open");
        }
    }
}

#[test]
fn silence_is_quick() {
    let mut chain = Chain::new(only(Noise::Standard, Opens::ForSpeech));
    frames("in").iter_mut().for_each(|frame| _ = chain.process(frame));
    let mut time = || {
        let started = Instant::now();
        (0..300).for_each(|_| _ = chain.process(&mut [0.; FRAME]));
        started.elapsed() / 300
    };
    time();
    let each = time();
    assert!(each < Duration::from_millis(1), "{each:?} for 10 ms of silence");
}

/// A voice from the speakers, 45 ms later and quieter in the microphone, with some of the room in it.
#[test]
fn cancels_echo() {
    let playing: Vec<Frame> = frames("in").into_iter().take(100).cycle().take(1200).collect();
    let far = playing.as_flattened();
    let echo = |i: usize| -> f32 {
        [(2160, 0.3), (2700, 0.12), (3900, 0.05)]
            .iter()
            .map(|(late, loud)| if i < *late { 0. } else { far[i - late] * loud })
            .sum()
    };
    let quieter = |echo_cancelling| {
        let mut chain = Chain::new(Settings {
            echo_cancelling,
            ..only(Noise::Off, Opens::From(ALWAYS_OPEN_DB))
        });
        let (mut before, mut after) = (0., 0.);
        for (n, playing) in playing.iter().enumerate() {
            chain.playing(playing);
            let mut frame: Frame = std::array::from_fn(|i| echo(n * FRAME + i));
            if n >= 600 {
                before += loudness(&frame);
            }
            chain.process(&mut frame);
            if n >= 600 {
                after += loudness(&frame);
            }
        }
        (before - after) / 600.
    };
    assert!(quieter(false).abs() < 1.);
    let by = quieter(true);
    assert!(by > 20., "only {by:.0} dB quieter");
}

#[test]
fn settings_change_as_it_goes() {
    let mut chain = Chain::new(only(Noise::Off, Opens::From(ALWAYS_OPEN_DB)));
    let voice = frames("in");
    let mut go = |settings: Settings| {
        chain.set(settings);
        // The gate takes 0.4 s to shut.
        let loud = voice[..90].iter().map(|frame| {
            let mut frame = *frame;
            chain.process(&mut frame);
            loudness(&frame)
        });
        loud.skip(45).fold(-100., f64::max)
    };
    let plain = go(only(Noise::Off, Opens::From(ALWAYS_OPEN_DB)));
    let louder = go(Settings { volume: 2., ..only(Noise::Off, Opens::From(ALWAYS_OPEN_DB)) });
    assert!((louder - plain - 6.02).abs() < 0.1, "{plain} then {louder}");
    assert_eq!(go(only(Noise::Off, Opens::From(0.))), -100., "the gate shuts");
    for noise in [Noise::Standard, Noise::WebRtc, Noise::Strong] {
        assert!(
            go(Settings { noise, ..Settings::default() }) > -40.,
            "{noise:?}: a voice still comes through"
        );
    }
}

impl Chain {
    fn wait_for_strong(&mut self) {
        while self.is_loading() {
            sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn loudness_as_todays() {
    assert_eq!(loudness(&[0.; FRAME]), -100.);
    assert!(loudness(&[1.; FRAME]).abs() < 0.01);
    assert!((loudness(&[0.01; FRAME]) + 40.).abs() < 0.01);
}

#[test]
fn push_to_talk_holds_it_back() {
    let settings =
        |is_held_back| Settings { is_held_back, ..only(Noise::Off, Opens::From(ALWAYS_OPEN_DB)) };
    let mut chain = Chain::new(settings(true));
    let mut next = |is_held_back| {
        chain.set(settings(is_held_back));
        let mut frame = [0.5; FRAME];
        chain.process(&mut frame);
        frame
    };
    assert_eq!(next(true), [0.; FRAME]);
    // The gate's wide open, which takes a moment as well: 20 ms, and as long again to be sure of it.
    let opening = next(false);
    assert!(opening.is_sorted(), "it doesn't click");
    (0..4).for_each(|_| _ = next(false));
    assert_eq!(next(false), [0.5; FRAME]);
    let closing = [next(true), next(true)];
    assert!(closing.as_flattened().is_sorted_by(|a, b| a >= b) && closing[0][FRAME - 1] > 0.);
    assert_eq!(closing[1][FRAME - 1], 0.);
    assert_eq!(next(true), [0.; FRAME]);
}
