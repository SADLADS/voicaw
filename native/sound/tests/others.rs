//! What other programs play, heard by copies of this test. On Windows its real sound, with speakers but nobody listening
//! (GitHub's: windows/sound-card.ps1); on Linux PulseAudio and PipeWire of the test's own.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::f32::consts::TAU;
#[cfg(windows)]
use std::process::Child;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[cfg(windows)]
use voicaw_sound::{Error, Heard, Microphone, Settings};
use voicaw_sound::{Others, Playing, RATE, Sound, Speakers, Whose};

const SECOND: Duration = Duration::from_secs(1);

/// Another copy of this program, doing only `what`.
#[cfg(windows)]
fn copy(what: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", what, "--ignored", "--nocapture"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

fn tone(played: Arc<AtomicUsize>) -> Speakers {
    Speakers::open(&Sound::default(), None, &Playing::default(), move |samples, delay| {
        // PulseAudio's speakers that aren't there begin with a delay of a second or more.
        assert!(cfg!(target_os = "linux") || delay < SECOND);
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

#[cfg(windows)]
#[test]
fn hears_the_programs_it_should() {
    assert!(Others::can_be_heard());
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

#[cfg(target_os = "linux")]
mod linux {
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Child;
    use std::{env, fs};

    use super::*;

    /// Ended with the test.
    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A sound server with speakers that nobody hears.
    struct Server {
        folder: PathBuf,
        _running: Vec<Running>,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self._running.clear();
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    impl Server {
        fn start(kind: &str, programs: &[&[&str]]) -> Self {
            let folder = env::temp_dir().join(format!("voicaw-{kind}-{}", std::process::id()));
            fs::create_dir_all(folder.join("pulse")).unwrap();
            let config = folder.join("config/wireplumber/wireplumber.conf.d");
            fs::create_dir_all(&config).unwrap();
            let none = "wireplumber.profiles = { main = { hardware.audio = disabled, \
                        hardware.bluetooth = disabled, hardware.video-capture = disabled } }";
            fs::write(config.join("no-hardware.conf"), none).unwrap();
            let mut server = Self { folder, _running: Vec::new() };
            for program in programs {
                let socket = format!("socket={}/pulse/native", server.folder.display());
                let mut command = server.runs(program[0]);
                command.args(program[1..].iter().map(|it| it.replace("SOCKET", &socket)));
                server._running.push(Running(command.stderr(Stdio::null()).spawn().unwrap()));
                sleep(SECOND / 2);
            }
            let speakers = ["load-module", "module-null-sink", "sink_name=speakers"];
            let from = Instant::now();
            while !server.asks(&speakers) {
                assert!(from.elapsed() < 10 * SECOND, "no {kind}");
                sleep(SECOND / 10);
            }
            assert!(server.asks(&["set-default-sink", "speakers"]));
            server
        }

        fn runs(&self, program: &str) -> Command {
            let mut command = Command::new(program);
            command
                .env("XDG_RUNTIME_DIR", &self.folder)
                .env("HOME", &self.folder)
                .env("XDG_CONFIG_HOME", self.folder.join("config"))
                // The computer's own sound cards can't be reached, whatever goes wrong.
                .env("ALSA_CONFIG_PATH", "/dev/null");
            for name in ["PULSE_SERVER", "PULSE_RUNTIME_PATH", "PULSE_COOKIE"] {
                command.env_remove(name);
            }
            command.env_remove("DBUS_SESSION_BUS_ADDRESS");
            command
        }

        fn asks(&self, what: &[&str]) -> bool {
            let said = self.runs("pactl").args(what).output().unwrap();
            said.status.success()
        }

        /// A copy of this test, doing only `what`.
        fn copy(&self, what: &str) -> Command {
            let mut command = self.runs(env::current_exe().unwrap().to_str().unwrap());
            command.args(["--exact", what, "--ignored", "--nocapture"]).stdout(Stdio::piped());
            command
        }

        /// How loud, and how many seconds came in one.
        fn hears(&self, what: &str) -> (f32, f32) {
            let said = self.copy(what).output().unwrap();
            let said = String::from_utf8(said.stdout).unwrap();
            let numbers = said.split("heard ").nth(1).unwrap_or_else(|| panic!("{said}"));
            let mut numbers = numbers.split_whitespace().map(|it| it.parse().unwrap());
            (numbers.next().unwrap(), numbers.next().unwrap())
        }
    }

    /// With what it plays itself, and what one that it started does.
    #[test]
    #[ignore = "only started by the others, to listen beside its own sound"]
    fn listens_and_plays() {
        assert!(Others::can_be_heard());
        let _speakers = tone(Arc::default());
        let program = env::current_exe().unwrap();
        let mut child = Command::new(program);
        child.args(["--exact", "plays", "--ignored"]).stdout(Stdio::null());
        let _child = Running(child.spawn().unwrap());
        sleep(SECOND);
        let (loud, time) = heard(Whose::AllButOurs);
        println!("heard {loud} {time}");
    }

    fn hears_only_others(server: &Server) {
        let (loud, time) = server.hears("linux::listens_and_plays");
        assert!(loud < -80. && (time - 1.).abs() < 0.05, "ours: {loud} dB, {time}");
        // Not one of the listening one's: this one started both.
        let _player = Running(server.copy("plays").process_group(0).spawn().unwrap());
        sleep(SECOND);
        let (loud, time) = server.hears("linux::listens_and_plays");
        // As loud as it's played, and once.
        assert!((loud + 13.5).abs() < 1. && (time - 1.).abs() < 0.05, "theirs: {loud} dB, {time}");
        // What passes the speakers' sound on, ours with it, isn't a program.
        let passes = ["load-module", "module-loopback", "source=speakers.monitor", "sink=other"];
        assert!(server.asks(&["load-module", "module-null-sink", "sink_name=other"]));
        assert!(server.asks(&passes));
        let (again, _) = server.hears("linux::listens_and_plays");
        assert!((again - loud).abs() < 0.5, "passed on: {again} dB, {loud} before");
    }

    #[test]
    fn hears_all_but_ours_on_pulseaudio() {
        let module = "module-native-protocol-unix auth-anonymous=1 SOCKET";
        let quiet = ["--exit-idle-time=-1", "--use-pid-file=no"];
        let program = ["pulseaudio", "-n", "--daemonize=no", quiet[0], quiet[1], "-L", module];
        hears_only_others(&Server::start("pulseaudio", &[&program]));
    }

    #[test]
    fn hears_all_but_ours_on_pipewire() {
        let programs: [&[&str]; 3] = [&["pipewire"], &["wireplumber"], &["pipewire-pulse"]];
        hears_only_others(&Server::start("pipewire", &programs));
    }
}
