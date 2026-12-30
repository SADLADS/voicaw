//! Sharing windows and screens of an X server of its own: their colours, their size, the pointer, and their end.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use voicaw_screen::{Error, Id, Look, Picture, Quality, Sharing, Small, Source, looks, sources};
use x11rb::connection::Connection as _;
use x11rb::protocol::randr::{ConnectionExt as _, MonitorInfo};
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, CreateGCAux, CreateWindowAux, PropMode,
    Rectangle, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const SOON: Duration = Duration::from_secs(5);
/// What they are, and what that is in a picture.
const RED: (u32, [u8; 3]) = (0xc8_3c1e, [101, 94, 192]);
const BLUE: (u32, [u8; 3]) = (0x00_00ff, [41, 240, 110]);
const BLACK: [u8; 3] = [16, 128, 128];

#[test]
fn shares_what_an_x_server_has() {
    let mut server = Command::new("Xvfb")
        .args(["-displayfd", "1", "-noreset", "-screen", "0", "1600x900x24"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("Xvfb is there");
    let mut display = String::new();
    BufReader::new(server.stdout.take().unwrap()).read_line(&mut display).unwrap();
    let went = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "on_that_server", "--ignored", "--nocapture"])
        .env("DISPLAY", format!(":{}", display.trim()))
        .status();
    server.kill().unwrap();
    server.wait().unwrap();
    assert!(went.unwrap().success());
}

struct Desk {
    x: RustConnection,
    root: Window,
}

impl Desk {
    fn new() -> Self {
        let (x, screen) = x11rb::connect(None).unwrap();
        let root = x.setup().roots[screen].root;
        Self { x, root }
    }

    fn window(&self, name: &str, (x, y): (i16, i16), colour: u32) -> Window {
        let window = self.x.generate_id().unwrap();
        let about = CreateWindowAux::new().background_pixel(colour);
        let kind = WindowClass::INPUT_OUTPUT;
        let _ =
            self.x.create_window(0, window, self.root, x, y, 640, 480, 0, kind, 0, &about).unwrap();
        let title = AtomEnum::WM_NAME;
        let _ = self
            .x
            .change_property8(PropMode::REPLACE, window, title, AtomEnum::STRING, name.as_bytes())
            .unwrap();
        self.x.map_window(window).unwrap().check().unwrap();
        window
    }

    fn says(&self, window: Window, what: &str, kind: &str, value: u32) {
        let atom =
            |name: &str| self.x.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let (what, kind) = (atom(what), atom(kind));
        let said = self.x.change_property32(PropMode::REPLACE, window, what, kind, &[value]);
        said.unwrap().check().unwrap();
    }

    fn paint(&self, window: Window, colour: u32, part: Rectangle) {
        let pen = self.x.generate_id().unwrap();
        self.x.create_gc(pen, window, &CreateGCAux::new().foreground(colour)).unwrap();
        self.x.poly_fill_rectangle(window, pen, &[part]).unwrap();
        self.x.free_gc(pen).unwrap().check().unwrap();
    }

    fn point_at(&self, x: i16, y: i16) {
        self.x.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x, y).unwrap().check().unwrap();
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Seen {
    size: (u32, u32),
    /// Those at the given places, in eighths.
    colours: Vec<[u8; 3]>,
    /// How many aren't as the first of those.
    others: usize,
}

const PLACES: [(u32, u32); 3] = [(1, 1), (4, 4), (7, 7)];

fn look(it: Picture<'_>) -> Seen {
    let at = |x: u32, y: u32| {
        let (x, y) = (x as usize, y as usize);
        let colour = y / 2 * it.colour_row + x / 2 * 2;
        [it.brightness[y * it.brightness_row + x], it.colour[colour], it.colour[colour + 1]]
    };
    let colours = PLACES.map(|(x, y)| at(it.width * x / 8, it.height * y / 8)).to_vec();
    let others = it.brightness.iter().filter(|one| one.abs_diff(colours[0][0]) > 8).count();
    Seen { size: (it.width, it.height), colours, others }
}

fn is(seen: [u8; 3], right: [u8; 3]) -> bool {
    seen.iter().zip(right).all(|(seen, right)| seen.abs_diff(right) <= 2)
}

fn share(id: Id, height: Option<u32>, per_second: u32) -> (Sharing, Receiver<Seen>) {
    let (see, seen) = channel();
    let on_picture = move |picture: Picture<'_>| see.send(look(picture)).unwrap_or_default();
    (Sharing::start(id, Quality { height, per_second }, on_picture).unwrap(), seen)
}

fn until(what: &str, seen: &Receiver<Seen>, is_it: impl Fn(&Seen) -> bool) -> Seen {
    let (end, mut last) = (Instant::now() + SOON, None);
    while Instant::now() < end {
        match seen.recv_timeout(SOON) {
            Ok(seen) if is_it(&seen) => return seen,
            Ok(seen) => last = Some(seen),
            Err(_) => break,
        }
    }
    panic!("{what}: the last was {last:?}");
}

#[test]
#[ignore = "only started by the other, with a server of its own"]
fn on_that_server() {
    let desk = Desk::new();
    desk.point_at(1500, 800);
    let shared = desk.window("Shared", (50, 50), RED.0);
    desk.says(shared, "_NET_WM_PID", "CARDINAL", 77);
    let front = desk.window("In front", (250, 150), BLUE.0);
    // None of these is one to share.
    let ours = desk.window("Ours", (900, 500), 0);
    desk.says(ours, "_NET_WM_PID", "CARDINAL", std::process::id());
    let small = desk.window("Minimised", (900, 500), 0);
    desk.says(small, "WM_STATE", "WM_STATE", 3);
    let bar = desk.window("A bar", (900, 500), 0);
    let kind = desk.x.intern_atom(false, b"_NET_WM_WINDOW_TYPE_DOCK").unwrap().reply().unwrap();
    desk.says(bar, "_NET_WM_WINDOW_TYPE", "ATOM", kind.atom);
    desk.window("", (900, 500), 0);
    let there = sources();
    let windows: Vec<_> = there.iter().filter(|it| matches!(it.id, Id::Window(_))).collect();
    let is = |it: &Source, name: &str, process: u32| (&*it.name, it.process) == (name, process);
    assert!(is(windows[0], "In front", 0) && is(windows[1], "Shared", 77), "{there:#?}");
    assert_eq!(windows.len(), 2);
    assert!(matches!(there[0].id, Id::Screen(_)) && there.len() == 3);

    they_look_as_they_are(&desk, &there, shared);
    a_window(&desk, (shared, front));
    a_screen(&desk, there[0].id);
}

fn they_look_as_they_are(desk: &Desk, there: &[Source], shared: Window) {
    let atom =
        |name: &str| desk.x.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
    // A small one, and a large one that's green and half see-through.
    let mut icons = vec![16, 16];
    icons.extend([0xffff_0000; 256]);
    icons.extend([64, 64]);
    icons.extend([0x8000_ff00; 4096]);
    let (name, kind) = (atom("_NET_WM_ICON"), AtomEnum::CARDINAL);
    let said = desk.x.change_property32(PropMode::REPLACE, shared, name, kind, &icons);
    said.unwrap().check().unwrap();
    let mut ids: Vec<_> = there.iter().map(|it| it.id).collect();
    ids.push(Id::Window(0x7f_ffff));
    let looks = looks(&ids);
    let at = |small: &Small, x: u32, y: u32| {
        let from = ((y * small.width + x) * 4) as usize;
        <[u8; 4]>::try_from(&small.pixels[from..from + 4]).unwrap()
    };
    let (red, blue) = ([0x1e, 0x3c, 0xc8, 255], [255, 0, 0, 255]);
    let [screen, front, window, gone] = &looks[..] else { panic!("{looks:?}") };
    let picture = screen.picture.as_ref().unwrap();
    assert_eq!(((picture.width, picture.height), &screen.icon), ((384, 216), &None));
    assert_eq!([at(picture, 20, 20), at(picture, 100, 60)], [red, blue]);
    let picture = front.picture.as_ref().unwrap();
    assert_eq!(((picture.width, picture.height), &front.icon), ((288, 216), &None));
    assert_eq!(at(picture, 5, 5), blue);
    let icon = window.icon.as_ref().unwrap();
    assert_eq!((icon.width, icon.height), (32, 32));
    let seen = at(icon, 9, 9);
    assert!(
        seen[1] >= 254 && seen[0] == 0 && seen[2] == 0 && seen[3].abs_diff(128) < 2,
        "{seen:?}"
    );
    assert_eq!(at(window.picture.as_ref().unwrap(), 5, 5), red);
    assert_eq!(gone, &Look::default());
}

fn a_window(desk: &Desk, (shared, front): (Window, Window)) {
    let id = Id::Window(shared as isize);
    let (sharing, seen) = share(id, None, 60);
    let whole =
        |seen: &Seen| seen.size == (640, 480) && seen.colours.iter().all(|it| is(*it, RED.1));
    let first = until("all of it, whatever's in front", &seen, whole);
    assert_eq!(first.others, 0);
    // Nothing changes: it only comes again for those who've just come.
    sleep(Duration::from_millis(2300));
    let count = seen.try_iter().count();
    assert!((1..=3).contains(&count), "{count} without a change");

    let part = Rectangle { x: 300, y: 220, width: 60, height: 60 };
    desk.paint(shared, BLUE.0, part);
    let painted = |seen: &Seen| is(seen.colours[1], BLUE.1) && seen.others == 3600;
    until("what's painted under the other", &seen, painted);
    desk.paint(shared, RED.0, part);
    until("and painted over", &seen, |seen| seen.others == 0);

    desk.point_at(100, 100);
    until("the pointer", &seen, |seen| (20..1000).contains(&seen.others));
    // Over the one in front.
    desk.point_at(500, 400);
    until("the pointer over another", &seen, |seen| seen.others == 0);
    drop(sharing);
    while seen.try_recv().is_ok() {}
    assert_eq!(seen.recv_timeout(Duration::from_millis(100)), Err(RecvTimeoutError::Disconnected));

    // Smaller, and no more often than asked.
    let (_sharing, seen) = share(id, Some(240), 15);
    until("half of it", &seen, |seen| seen.size == (320, 240) && is(seen.colours[2], RED.1));
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(2) {
        let colour = from.elapsed().subsec_millis();
        desk.paint(shared, colour, Rectangle { x: 0, y: 0, width: 9, height: 9 });
        sleep(Duration::from_millis(4));
    }
    let count = seen.try_iter().count();
    assert!((20..=32).contains(&count), "{count} in 2 seconds");

    let size = ConfigureWindowAux::new().width(900).height(300);
    desk.x.configure_window(shared, &size).unwrap().check().unwrap();
    until("its new size", &seen, |seen| seen.size == (426, 142) && is(seen.colours[2], RED.1));
    // On another desktop, or minimised: as it was.
    desk.x.unmap_window(shared).unwrap().check().unwrap();
    sleep(Duration::from_millis(1500));
    until("as it was", &seen, |seen| seen.size == (426, 142) && is(seen.colours[2], RED.1));
    desk.x.map_window(shared).unwrap().check().unwrap();
    desk.paint(shared, BLUE.0, Rectangle { x: 0, y: 0, width: 900, height: 300 });
    until("shown again", &seen, |seen| is(seen.colours[2], BLUE.1));

    desk.x.destroy_window(shared).unwrap().check().unwrap();
    let end = Instant::now() + SOON;
    while seen.recv_timeout(SOON).is_ok() {
        assert!(Instant::now() < end, "it goes on without the window");
    }
    let quality = Quality { height: None, per_second: 30 };
    assert!(matches!(Sharing::start(id, quality, |_| {}), Err(Error::Gone)));
    desk.x.unmap_window(front).unwrap().check().unwrap();
}

fn a_screen(desk: &Desk, all: Id) {
    let window = desk.window("On it", (1000, 100), RED.0);
    let higher = ConfigureWindowAux::new().height(700);
    desk.x.configure_window(window, &higher).unwrap().check().unwrap();
    let (sharing, seen) = share(all, Some(450), 30);
    let whole = |seen: &Seen| seen.size == (800, 450) && is(seen.colours[2], RED.1);
    let there = until("all of it", &seen, |seen| whole(seen));
    assert!(is(there.colours[0], BLACK), "{there:?}");
    drop(sharing);

    // As if there were two side by side.
    for (name, x) in [("left", 0), ("right", 800)] {
        let name = desk.x.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let about = MonitorInfo {
            name,
            x,
            width: 800,
            height: 900,
            width_in_millimeters: 200,
            height_in_millimeters: 225,
            primary: x > 0,
            ..MonitorInfo::default()
        };
        desk.x.randr_set_monitor(desk.root, about).unwrap().check().unwrap();
    }
    let there = sources();
    let right = there[0].id;
    let (_sharing, seen) = share(right, None, 30);
    let its = |seen: &Seen| seen.size == (800, 900) && is(seen.colours[1], RED.1);
    let there = until("the main one, first in the list", &seen, its);
    assert!(is(there.colours[0], BLACK), "{there:?}");
    // Only its own changes are looked at.
    while seen.try_recv().is_ok() {}
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(1) {
        desk.paint(
            desk.root,
            from.elapsed().subsec_millis(),
            Rectangle { x: 5, y: 5, width: 9, height: 9 },
        );
        sleep(Duration::from_millis(4));
    }
    let count = seen.try_iter().count();
    assert!(count <= 2, "{count} of the other one");
}
