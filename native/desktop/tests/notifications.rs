//! Notifications on Linux, on a D-Bus of their own with a stand-in for the desktop that shows them.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use voicaw_desktop::notifications::{Clicked, Notification, Notifications};
use voicaw_desktop::{App, Picture, Place};
use zbus::blocking::{Connection, connection::Builder};
use zbus::interface;
use zbus::zvariant::OwnedValue;

const NAME: &str = "org.freedesktop.Notifications";
const PLACE: &str = "/org/freedesktop/Notifications";
const SOON: Duration = Duration::from_secs(5);

struct Bus(Child, String);

impl Bus {
    fn start() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
        Self(daemon, address.trim().into())
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Debug, PartialEq)]
enum Asked {
    Show { title: String, body: String, picture: Option<(i32, i32, i32, usize)>, silent: bool },
    Close(u32),
}

struct Desktop {
    asked: Sender<Asked>,
    next: u32,
    can: Vec<String>,
}

#[interface(name = "org.freedesktop.Notifications")]
impl Desktop {
    #[expect(clippy::too_many_arguments)]
    fn notify(
        &mut self,
        app: String,
        replaces: u32,
        _icon: String,
        title: String,
        body: String,
        actions: Vec<String>,
        mut hints: HashMap<String, OwnedValue>,
        _expires: i32,
    ) -> u32 {
        assert_eq!((app.as_str(), replaces), ("Voicaw", 0));
        assert_eq!(actions, ["default", "Open"]);
        type Data = (i32, i32, i32, bool, i32, i32, Vec<u8>);
        let picture = hints.remove("image-data").map(|data| {
            let (width, height, row, _, _, _, bytes) = Data::try_from(data).unwrap();
            (width, height, row, bytes.len())
        });
        let silent = hints.remove("suppress-sound").is_some_and(|it| it.try_into().unwrap());
        self.asked.send(Asked::Show { title, body, picture, silent }).unwrap();
        self.next += 1;
        self.next
    }

    fn close_notification(&self, id: u32) {
        self.asked.send(Asked::Close(id)).unwrap();
    }

    fn get_capabilities(&self) -> Vec<String> {
        self.can.clone()
    }
}

fn desktop(bus: &Bus, can: &[&str]) -> (Connection, Receiver<Asked>) {
    let (asked, asks) = channel();
    let can = can.iter().map(|can| (*can).into()).collect();
    let connection = Builder::address(bus.1.as_str())
        .unwrap()
        .serve_at(PLACE, Desktop { asked, next: 0, can })
        .unwrap()
        .name(NAME)
        .unwrap()
        .build()
        .unwrap();
    (connection, asks)
}

fn app(bus: &Bus) -> (Notifications, Receiver<Clicked>) {
    let (click, clicks) = channel();
    let app = App { id: "voicaw".into(), name: "Voicaw".into() };
    let clicked = move |clicked| click.send(clicked).unwrap();
    (Notifications::new(app, Place::Bus(bus.1.clone()), clicked).unwrap(), clicks)
}

fn about(tag: &str, body: &str) -> Notification {
    Notification {
        tag: Some(tag.into()),
        title: "Someone".into(),
        body: body.into(),
        picture: None,
        opens: format!("/chat/{tag}"),
        open_label: "Open".into(),
    }
}

fn shown(body: &str) -> Asked {
    Asked::Show { title: "Someone".into(), body: body.into(), picture: None, silent: true }
}

#[test]
fn shows_replaces_and_takes_down() {
    let bus = Bus::start();
    let (_desktop, asked) = desktop(&bus, &["body"]);
    let (app, _) = app(&bus);
    // Before there's any, nothing's asked.
    app.close("a");
    app.show(about("a", "1 < 2 & <b>3</b>"));
    assert_eq!(asked.recv_timeout(SOON), Ok(shown("1 < 2 & <b>3</b>")));
    app.show(about("b", "another"));
    assert_eq!(asked.recv_timeout(SOON), Ok(shown("another")));
    app.show(about("a", "newer"));
    assert_eq!(asked.recv_timeout(SOON), Ok(Asked::Close(1)));
    assert_eq!(asked.recv_timeout(SOON), Ok(shown("newer")));
    app.close("a");
    assert_eq!(asked.recv_timeout(SOON), Ok(Asked::Close(3)));
    app.close("a");
    app.close("b");
    assert_eq!(asked.recv_timeout(SOON), Ok(Asked::Close(2)));
}

#[test]
fn says_which_was_clicked() {
    let bus = Bus::start();
    let (desktop, asked) = desktop(&bus, &["body", "body-markup"]);
    let (app, clicks) = app(&bus);
    app.show(about("a", "1 < 2 & <b>3</b>"));
    assert_eq!(asked.recv_timeout(SOON), Ok(shown("1 &lt; 2 &amp; &lt;b&gt;3&lt;/b&gt;")));
    app.show(about("b", "another"));
    asked.recv_timeout(SOON).unwrap();
    let says = |signal: &str, about: (u32, &str)| {
        desktop.emit_signal(None::<&str>, PLACE, NAME, signal, &about).unwrap();
    };
    says("ActionInvoked", (1, "default"));
    let click = |tag: &str, token: Option<&str>| {
        Ok(Clicked { opens: format!("/chat/{tag}"), token: token.map(Into::into) })
    };
    assert_eq!(clicks.recv_timeout(SOON), click("a", None));
    says("ActivationToken", (2, "a token"));
    says("ActionInvoked", (2, "default"));
    assert_eq!(clicks.recv_timeout(SOON), click("b", Some("a token")));
    // Another program's, and one that's gone.
    says("ActionInvoked", (7, "default"));
    desktop.emit_signal(None::<&str>, PLACE, NAME, "NotificationClosed", &(1u32, 2u32)).unwrap();
    says("ActionInvoked", (1, "default"));
    says("ActionInvoked", (2, "default"));
    assert_eq!(clicks.recv_timeout(SOON), click("b", None));
}

#[test]
fn gives_the_picture_and_not_too_much_text() {
    let bus = Bus::start();
    let (_desktop, asked) = desktop(&bus, &[]);
    let (app, _) = app(&bus);
    let picture = Picture { width: 3, height: 2, pixels: vec![9; 24] };
    let long = "ä".repeat(900);
    app.show(Notification {
        picture: Some(picture.clone()),
        title: long.clone(),
        ..about("a", &long)
    });
    let (title, body) = ("ä".repeat(200), "ä".repeat(500));
    let picture_shown = Some((3, 2, 12, 24));
    assert_eq!(
        asked.recv_timeout(SOON),
        Ok(Asked::Show { title, body, picture: picture_shown, silent: true })
    );
    app.show(Notification { picture: Some(Picture { height: 3, ..picture }), ..about("b", "x") });
    assert_eq!(asked.recv_timeout(SOON), Ok(shown("x")));
}

#[test]
fn goes_on_without_a_desktop_and_with_the_next() {
    let bus = Bus::start();
    let (app, _) = app(&bus);
    app.show(about("a", "nobody sees"));
    app.close("a");
    std::thread::sleep(Duration::from_millis(300));
    let (first, asked) = desktop(&bus, &[]);
    app.show(about("a", "one"));
    assert_eq!(asked.recv_timeout(SOON), Ok(shown("one")));
    first.close().unwrap();
    let (_second, asked) = desktop(&bus, &[]);
    std::thread::sleep(Duration::from_millis(300));
    app.show(about("a", "two"));
    // Not to take down its number 1, which would be somebody else's.
    assert_eq!(asked.recv_timeout(SOON), Ok(shown("two")));
}
