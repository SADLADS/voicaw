//! Whether the computer's locked, by a system of the test's own, and for how long it wasn't used, by a screen of its own.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, unsafe_code)]

mod bus;

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use bus::Bus;
use futures::executor::block_on;
use voicaw_desktop::Place;
use voicaw_desktop::idle::idle;
use zbus::blocking::connection::Builder;
use zbus::interface;

struct Session(bool);

#[interface(name = "org.freedesktop.login1.Session")]
impl Session {
    #[zbus(property)]
    fn locked_hint(&self) -> bool {
        self.0
    }
}

/// One test, as what it's told by is the whole program's.
#[test]
fn says_since_when_and_whether_it_is_locked() {
    let bus = Bus::start();
    let place = Place::Bus(bus.1.clone());
    // SAFETY: nothing else runs in this program yet.
    unsafe {
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::remove_var("XDG_SESSION_TYPE");
        std::env::set_var("DISPLAY", ":nowhere");
    }
    assert_eq!(block_on(idle(&place)), None);

    let mut screen = Command::new("Xvfb")
        .args(["-displayfd", "1", "-noreset", "-nolisten", "tcp", "-screen", "0", "64x64x24"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut number = String::new();
    BufReader::new(screen.stdout.take().unwrap()).read_line(&mut number).unwrap();
    // SAFETY: as above: what was asked before has been answered.
    unsafe { std::env::set_var("DISPLAY", format!(":{}", number.trim())) };
    sleep(Duration::from_millis(300));
    let first = block_on(idle(&place)).unwrap();
    assert!(!first.is_locked);
    sleep(Duration::from_millis(500));
    let then = block_on(idle(&place)).unwrap().since;
    assert!(then >= first.since + Duration::from_millis(400), "{first:?}, then {then:?}");

    let path = "/org/freedesktop/login1/session/auto";
    let builder = Builder::address(bus.1.as_str()).unwrap().name("org.freedesktop.login1").unwrap();
    let _session = builder.serve_at(path, Session(true)).unwrap().build().unwrap();
    assert!(block_on(idle(&place)).unwrap().is_locked);

    // SAFETY: as above.
    unsafe { std::env::set_var("XDG_SESSION_TYPE", "wayland") };
    assert_eq!(block_on(idle(&place)), None);
    screen.kill().unwrap();
    screen.wait().unwrap();
}
