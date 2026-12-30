//! The screen kept on, by a desktop of the test's own.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

mod bus;

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use bus::Bus;
use voicaw_desktop::awake::Awake;
use voicaw_desktop::{App, Place};
use zbus::blocking::connection::{Builder, Connection};
use zbus::interface;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

const SOON: Duration = Duration::from_secs(5);
const REQUEST: &str = "/org/freedesktop/portal/desktop/request/1";

/// Says what it's asked.
struct ScreenSaver(Sender<String>);

#[interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    fn inhibit(&self, app: &str, why: &str) -> u32 {
        self.0.send(format!("{app}: {why}")).unwrap();
        7
    }

    fn un_inhibit(&self, cookie: u32) {
        self.0.send(format!("no longer {cookie}")).unwrap();
    }
}

struct Portal(Sender<String>);

#[interface(name = "org.freedesktop.portal.Inhibit")]
impl Portal {
    fn inhibit(
        &self,
        _window: &str,
        what: u32,
        options: HashMap<String, OwnedValue>,
    ) -> OwnedObjectPath {
        let why = <&str>::try_from(&options["reason"]).unwrap();
        self.0.send(format!("{what}: {why}")).unwrap();
        ObjectPath::try_from(REQUEST).unwrap().into()
    }
}

struct Request(Sender<String>);

#[interface(name = "org.freedesktop.portal.Request")]
impl Request {
    fn close(&self) {
        self.0.send("no longer".into()).unwrap();
    }
}

fn desktop(
    name: &str,
    serve: impl FnOnce(Builder<'static>, Sender<String>) -> Builder<'static>,
) -> (Bus, Connection, Receiver<String>) {
    let bus = Bus::start();
    let (says, said) = channel();
    let builder = Builder::address(bus.1.as_str()).unwrap().name(name.to_owned()).unwrap();
    let connection = serve(builder, says).build().unwrap();
    (bus, connection, said)
}

fn keep(bus: &Bus) -> Awake {
    let app = App { id: "voicaw".into(), name: "Voicaw".into() };
    Awake::keep(&app, &Place::Bus(bus.1.clone()), "In a call".into())
}

#[test]
fn a_desktop_is_asked_and_told_when_its_over() {
    let (bus, _connection, said) = desktop("org.freedesktop.ScreenSaver", |builder, says| {
        builder.serve_at("/org/freedesktop/ScreenSaver", ScreenSaver(says)).unwrap()
    });
    let awake = keep(&bus);
    assert_eq!(said.recv_timeout(SOON).unwrap(), "Voicaw: In a call");
    assert!(said.recv_timeout(Duration::from_millis(100)).is_err());
    drop(awake);
    assert_eq!(said.recv_timeout(SOON).unwrap(), "no longer 7");
}

#[test]
fn the_portal_is_without_one() {
    let (bus, _connection, said) = desktop("org.freedesktop.portal.Desktop", |builder, says| {
        let builder = builder.serve_at(REQUEST, Request(says.clone())).unwrap();
        builder.serve_at("/org/freedesktop/portal/desktop", Portal(says)).unwrap()
    });
    let awake = keep(&bus);
    assert_eq!(said.recv_timeout(SOON).unwrap(), "8: In a call");
    drop(awake);
    assert_eq!(said.recv_timeout(SOON).unwrap(), "no longer");
}
