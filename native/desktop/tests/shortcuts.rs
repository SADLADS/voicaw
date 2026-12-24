//! Shortcuts on Wayland, on a D-Bus of their own with a stand-in for the system that hands them out.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use futures::executor::block_on;
use voicaw_desktop::keyboard::{Heard, Keyboard, Wanted};
use voicaw_desktop::{App, Place};
use zbus::blocking::{Connection, connection::Builder, fdo::DBusProxy};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{interface, names::BusName};

mod bus;
use bus::Bus;

const PLACE: &str = "/org/freedesktop/portal/desktop";
const SOON: Duration = Duration::from_secs(5);

type About = HashMap<String, OwnedValue>;

/// Who asked, and for what.
type Asked = (String, Vec<(String, String, String)>);

struct Portal {
    asked: Sender<Asked>,
}

/// The app's, for its request or session named `token`.
fn path(kind: &str, asker: &Header<'_>, token: &OwnedValue) -> OwnedObjectPath {
    let asker = asker.sender().unwrap().trim_start_matches(':').replace('.', "_");
    let token = <&str>::try_from(token).unwrap();
    ObjectPath::try_from(format!("{PLACE}/{kind}/{asker}/{token}")).unwrap().into()
}

async fn respond(
    on: &SignalEmitter<'_>,
    request: &OwnedObjectPath,
    refused: u32,
    answer: HashMap<&str, Value<'_>>,
) {
    let interface = "org.freedesktop.portal.Request";
    on.connection()
        .emit_signal(None::<&str>, request, interface, "Response", &(refused, answer))
        .await
        .unwrap();
}

#[interface(name = "org.freedesktop.portal.GlobalShortcuts")]
impl Portal {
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

    /// Someone who never wants "unwanted", has no key for "keyless", and says no to everything with "no" in it.
    async fn bind_shortcuts(
        &self,
        session: OwnedObjectPath,
        shortcuts: Vec<(String, About)>,
        _window: String,
        options: About,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] on: SignalEmitter<'_>,
    ) -> OwnedObjectPath {
        let request = path("request", &header, &options["handle_token"]);
        let text = |about: &About, what: &str| <&str>::try_from(&about[what]).unwrap().to_owned();
        let all = shortcuts.iter().map(|(name, about)| {
            (name.clone(), text(about, "description"), text(about, "preferred_trigger"))
        });
        self.asked.send((header.sender().unwrap().to_string(), all.collect())).unwrap();
        let has = |name: &str| shortcuts.iter().any(|(its, _)| its == name);
        if has("undecided") {
            return request;
        }
        let bound: Vec<(&str, HashMap<&str, Value<'_>>)> = shortcuts
            .iter()
            .filter(|(name, _)| name != "unwanted")
            .map(|(name, _)| {
                let key = if name == "keyless" { "" } else { "Press something" };
                (name.as_str(), HashMap::from([("trigger_description", key.into())]))
            })
            .collect();
        respond(&on, &request, has("no").into(), HashMap::from([("shortcuts", bound.into())]))
            .await;
        // Pressed at once, and one of another app's.
        for (session, name) in [(PLACE, "another"), (session.as_str(), "mute")] {
            let session = ObjectPath::try_from(session).unwrap();
            Self::activated(&on, session, name, 1, HashMap::new()).await.unwrap();
        }
        request
    }

    #[zbus(signal)]
    async fn activated(
        on: &SignalEmitter<'_>,
        session: ObjectPath<'_>,
        name: &str,
        at: u64,
        options: HashMap<&str, Value<'_>>,
    ) -> zbus::Result<()>;
}

fn portal(bus: &Bus) -> (Connection, Receiver<Asked>) {
    let (asked, asks) = channel();
    let connection = Builder::address(bus.1.as_str())
        .unwrap()
        .serve_at(PLACE, Portal { asked })
        .unwrap()
        .name("org.freedesktop.portal.Desktop")
        .unwrap()
        .build()
        .unwrap();
    (connection, asks)
}

fn app(bus: &Bus) -> (Keyboard, Receiver<Heard>) {
    let (hear, heard) = channel();
    let app = App { id: "voicaw".into(), name: "Voicaw".into() };
    let place = Place::Bus(bus.1.clone());
    (Keyboard::new(app, place, move |it| hear.send(it).unwrap()), heard)
}

fn wanted(name: &str, shortcut: &str) -> Wanted {
    let about = format!("Does {name}");
    Wanted { name: name.into(), about, shortcut: shortcut.parse().unwrap(), only_try: false }
}

#[test]
fn asks_for_them_and_hears_them() {
    let bus = Bus::start();
    let (connection, asked) = portal(&bus);
    let (mut app, heard) = app(&bus);
    let overlay = Wanted { only_try: true, ..wanted("overlay", "Control+Shift+O") };
    let all = vec![
        wanted("mute", "Control+Shift+M"),
        wanted("unwanted", "Super+Alt+PageUp"),
        wanted("keyless", "F13"),
        overlay,
    ];
    assert_eq!(block_on(app.set_shortcuts(all)), ["unwanted", "keyless"]);
    let (first, asks) = asked.recv_timeout(SOON).unwrap();
    let ask = |name: &str, key: &str| (name.into(), format!("Does {name}"), key.into());
    let expected =
        [ask("mute", "CTRL+SHIFT+m"), ask("unwanted", "ALT+LOGO+Page_Up"), ask("keyless", "F13")];
    assert_eq!(asks, expected);
    assert_eq!(heard.recv_timeout(SOON), Ok(Heard::Shortcut("mute".into())));

    // The person hasn't said yet, and others are wanted.
    drop(app.set_shortcuts(vec![wanted("undecided", "F9")]));
    let (second, _) = asked.recv_timeout(SOON).unwrap();
    assert_eq!(
        block_on(app.set_shortcuts(vec![wanted("mute", "F9"), wanted("no", "Control+num5")])),
        ["mute", "no"]
    );
    assert_eq!(asked.recv_timeout(SOON).unwrap().1[1].2, "CTRL+KP_5");
    assert!(block_on(app.set_shortcuts(Vec::new())).is_empty());
    // Which ended the ones before.
    let there = DBusProxy::new(&connection).unwrap();
    for name in [first, second] {
        let gone = || !there.name_has_owner(BusName::try_from(name.as_str()).unwrap()).unwrap();
        assert!(
            (0..50).any(|_| gone() || {
                std::thread::sleep(SOON / 100);
                false
            }),
            "{name}"
        );
    }
    assert!(heard.try_recv().is_err());
}

#[test]
fn says_so_without_a_portal() {
    let bus = Bus::start();
    let (mut app, _) = app(&bus);
    assert_eq!(block_on(app.set_shortcuts(vec![wanted("mute", "F9")])), ["mute"]);
}
