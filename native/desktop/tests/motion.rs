//! Less motion, asked of a desktop of the test's own.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

mod bus;

use std::collections::HashMap;

use bus::Bus;
use futures::executor::block_on;
use voicaw_desktop::{Place, motion::wants_less};
use zbus::zvariant::{OwnedValue, Value};
use zbus::{blocking::connection::Builder, fdo, interface};

/// Answers with what it has.
struct Settings(HashMap<&'static str, Value<'static>>);

#[interface(name = "org.freedesktop.portal.Settings")]
impl Settings {
    fn read_one(&self, group: &str, name: &str) -> fdo::Result<OwnedValue> {
        let found = self.0.get(format!("{group} {name}").as_str());
        let value = found.ok_or_else(|| fdo::Error::Failed("no such setting".into()))?;
        value.try_to_owned().map_err(|error| fdo::Error::Failed(error.to_string()))
    }
}

fn asked(settings: &[(&'static str, Value<'static>)]) -> bool {
    let bus = Bus::start();
    let settings = Settings(settings.iter().map(|(name, value)| (*name, value.clone())).collect());
    let _desktop = Builder::address(bus.1.as_str())
        .unwrap()
        .name("org.freedesktop.portal.Desktop")
        .unwrap()
        .serve_at("/org/freedesktop/portal/desktop", settings)
        .unwrap()
        .build()
        .unwrap();
    block_on(wants_less(&Place::Bus(bus.1.clone())))
}

#[test]
fn does_as_the_person_asked_the_system() {
    let every = "org.freedesktop.appearance reduced-motion";
    let gnome = "org.gnome.desktop.interface enable-animations";
    assert!(asked(&[(every, 1_u32.into())]));
    assert!(!asked(&[(every, 0_u32.into()), (gnome, false.into())]));
    assert!(asked(&[(gnome, false.into())]));
    assert!(!asked(&[(gnome, true.into())]));
    assert!(!asked(&[]));
}

#[test]
fn moves_if_nobody_can_say() {
    let bus = Bus::start();
    assert!(!block_on(wants_less(&Place::Bus(bus.1.clone()))));
    assert!(!block_on(wants_less(&Place::Bus("unix:path=/nowhere".into()))));
}
