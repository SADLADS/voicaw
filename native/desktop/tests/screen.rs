//! Asking what to share on Wayland, on a D-Bus of its own with a stand-in for the desktop that asks.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use futures::executor::block_on;
use futures::{FutureExt, future::select, pin_mut};
use voicaw_desktop::screen::{Chosen, ask};
use voicaw_desktop::{App, Place};
use zbus::blocking::fdo::DBusProxy;
use zbus::interface;
use zbus::message::Header;
use zbus::names::BusName;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedFd, OwnedObjectPath, Value};

mod bus;
mod standin;
use bus::Bus;
use standin::{About, path, respond};

const SOON: Duration = Duration::from_secs(5);

/// The person's answer: 0 for a window, 1 for nothing, 2 when it failed. 3 when they don't say.
struct Portal {
    says: u32,
    asked: Sender<(String, String)>,
    pipewire: Option<UnixStream>,
}

#[interface(name = "org.freedesktop.portal.ScreenCast")]
impl Portal {
    #[zbus(property)]
    fn available_source_types(&self) -> u32 {
        // A virtual one too, which nobody's asked for.
        7
    }

    #[zbus(property)]
    fn available_cursor_modes(&self) -> u32 {
        3
    }

    async fn create_session(
        &self,
        options: About,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] on: SignalEmitter<'_>,
    ) -> OwnedObjectPath {
        let request = path("request", &header, &options["handle_token"]);
        let session = path("session", &header, &options["session_handle_token"]);
        respond(&on, &request, 0, HashMap::from([("session_handle", session.as_str().into())]))
            .await;
        request
    }

    async fn select_sources(
        &self,
        _session: OwnedObjectPath,
        options: About,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] on: SignalEmitter<'_>,
    ) -> OwnedObjectPath {
        let number = |name: &str| u32::try_from(&options[name]).unwrap();
        let several = bool::try_from(&options["multiple"]).unwrap();
        let asked = format!("{} {} {several}", number("types"), number("cursor_mode"));
        self.asked.send((header.sender().unwrap().to_string(), asked)).unwrap();
        let request = path("request", &header, &options["handle_token"]);
        respond(&on, &request, 0, HashMap::new()).await;
        request
    }

    async fn start(
        &self,
        _session: OwnedObjectPath,
        _window: String,
        options: About,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] on: SignalEmitter<'_>,
    ) -> OwnedObjectPath {
        let request = path("request", &header, &options["handle_token"]);
        let about = HashMap::from([("source_type", Value::from(2u32))]);
        let streams = Value::from(vec![(42u32, about)]);
        if self.says < 3 {
            respond(&on, &request, self.says, HashMap::from([("streams", streams)])).await;
        }
        request
    }

    async fn open_pipe_wire_remote(
        &mut self,
        session: OwnedObjectPath,
        _options: About,
        #[zbus(signal_emitter)] on: SignalEmitter<'_>,
    ) -> OwnedFd {
        let interface = "org.freedesktop.portal.Session";
        let ends = (&session, interface, "Closed", &HashMap::<&str, Value<'_>>::new());
        let bus = on.connection();
        // Another's first.
        bus.emit_signal(None::<&str>, standin::PLACE, ends.1, ends.2, ends.3).await.unwrap();
        bus.emit_signal(None::<&str>, ends.0, ends.1, ends.2, ends.3).await.unwrap();
        OwnedFd::from(std::os::fd::OwnedFd::from(self.pipewire.take().unwrap()))
    }
}

#[test]
fn asks_the_person() {
    let app = App { id: "voicaw".into(), name: "Voicaw".into() };
    for says in 0..4 {
        let bus = Bus::start();
        let (asked, asks) = channel();
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        let there = standin::serve(&bus.1, Portal { says, asked, pipewire: Some(theirs) });
        let place = Place::Bus(bus.1.clone());
        let asking = ask(&app, &place);
        if says == 3 {
            // Whoever asked doesn't want to know any more.
            let (told, tells) = futures::channel::oneshot::channel();
            let waits = thread::spawn(move || {
                let asked = asks.recv_timeout(SOON).unwrap();
                thread::sleep(Duration::from_millis(100));
                told.send(()).unwrap();
                asked
            });
            {
                pin_mut!(asking);
                let first = block_on(select(asking, tells.map(|_| ())));
                assert!(matches!(first, futures::future::Either::Right(_)));
            }
            let who = waits.join().unwrap().0;
            let names = DBusProxy::new(&there).unwrap();
            let who = BusName::try_from(who).unwrap();
            let is_gone = (0..50).any(|_| {
                thread::sleep(SOON / 100);
                !names.name_has_owner(who.clone()).unwrap()
            });
            assert!(is_gone, "the dialog stays");
            continue;
        }
        let chosen = block_on(asking);
        // Screens and windows, with the pointer in them, and only one.
        assert_eq!(asks.recv_timeout(SOON).unwrap().1, "3 2 false");
        match says {
            0 => {
                let Chosen { pipewire, node, mut session } = chosen.unwrap().unwrap();
                assert_eq!(node, 42);
                UnixStream::from(pipewire).write_all(b"it").unwrap();
                let mut came = [0; 2];
                ours.read_exact(&mut came).unwrap();
                assert_eq!(&came, b"it");
                block_on(session.ends());
            }
            1 => assert!(chosen.unwrap().is_none()),
            _ => assert!(chosen.is_err()),
        }
    }
}

#[test]
fn says_so_without_a_portal() {
    let bus = Bus::start();
    let app = App { id: "voicaw".into(), name: "Voicaw".into() };
    assert!(block_on(ask(&app, &Place::Bus(bus.1.clone()))).is_err());
}
