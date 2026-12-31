//! A page of our own in the other process: on Linux on a screen of its own (Xvfb).
#![cfg(any(target_os = "linux", windows))]
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use voicaw_web::{Held, Mouse, News, Player, Size};

/// The left half goes from red to what was done with it, the right half is a video.
const PAGE: &str = r#"<!doctype html><body style="margin:0;background:#f00"><style>:fullscreen{background:#ff0}</style>
<video autoplay loop src="video.webm" style="position:absolute;left:100px;width:100px;height:100px;object-fit:fill"></video>
<a href="https://elsewhere.example/a" target="_blank" style="position:absolute;top:80px;left:0;width:50px;height:20px"></a>
<script>
const turn = (colour) => { document.body.style.background = colour; };
onmousedown = (event) => { if (event.clientY < 20) turn(document.hasFocus() ? '#00f' : '#0ff'); };
onkeydown = (event) => {
  if (event.key === 'k' && event.code === 'KeyK') turn('#0f0');
  if (event.key === 'ArrowLeft' && event.shiftKey) turn('#fff');
  if (event.key === 'f') document.documentElement.requestFullscreen();
};
document.onfullscreenchange = () => turn(document.fullscreenElement ? '#ff0' : '#000');
</script>"#;

#[cfg(target_os = "linux")]
mod screen {
    use std::io::Read;
    use std::process::{Child, Command, Stdio};

    pub struct Ended(Child);

    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn start() -> Ended {
        let screen = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "640x480x24"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut screen = Ended(screen.expect("Xvfb"));
        let mut number = [0; 8];
        let length = screen.0.stdout.as_mut().unwrap().read(&mut number).unwrap();
        let number = str::from_utf8(&number[..length]).unwrap().trim();
        // SAFETY: the only test here, and no other thread yet.
        #[allow(unsafe_code)]
        unsafe {
            std::env::set_var("DISPLAY", format!(":{number}"));
            // Not out loud.
            std::env::set_var("GST_PLUGIN_FEATURE_RANK", "fakeaudiosink:MAX");
        }
        screen
    }
}

/// Its port, and the Referer the page was asked for with.
fn site() -> (u16, Receiver<String>) {
    let video = concat!(env!("CARGO_MANIFEST_DIR"), "/../decoder/tests/samples/vp8.webm");
    let video = std::fs::read(video).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tell, referer) = channel();
    let video = Arc::new(video);
    thread::spawn(move || {
        // Browsers open some that they ask nothing with, or only later: nobody waits for those.
        for client in listener.incoming().flatten() {
            let (tell, video) = (tell.clone(), video.clone());
            thread::spawn(move || answer(client, &tell, &video));
        }
    });
    (port, referer)
}

fn answer(mut client: TcpStream, tell: &Sender<String>, video: &[u8]) {
    let mut lines = BufReader::new(client.try_clone().unwrap()).lines().map_while(Result::ok);
    let Some(first) = lines.next() else { return };
    let lines = lines.take_while(|line| !line.is_empty()).collect::<Vec<_>>();
    let (kind, body) = match first.split(' ').nth(1) {
        Some("/embed/x") => {
            let from = lines.iter().filter_map(|line| line.split_once(": "));
            let from = from.filter(|(name, _)| name.eq_ignore_ascii_case("referer"));
            let _ = tell.send(from.map(|(_, from)| from).collect());
            ("text/html", PAGE.as_bytes())
        }
        Some("/embed/video.webm") => ("video/webm", video),
        _ => ("text/plain", &[][..]),
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = client.write_all(head.as_bytes()).and_then(|()| client.write_all(body));
}

struct Shown {
    player: Player,
    news: Receiver<(News, Vec<u8>)>,
}

impl Shown {
    /// The first news that `is` wanted.
    fn wait<T>(&mut self, what: &str, is: impl Fn(&News, &[u8]) -> Option<T>) -> T {
        let until = Instant::now() + Duration::from_secs(15);
        let mut last = None;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let (news, pixels) =
                self.news.recv_timeout(left).unwrap_or_else(|_| panic!("no {what}, but {last:?}"));
            if let News::Unavailable(why) = &news {
                panic!("WebKitGTK (libwebkit2gtk-4.1-0) or WebView2 isn't there: {why}");
            }
            if matches!(news, News::Picture { .. }) {
                self.player.ask_next().unwrap();
            }
            if let Some(found) = is(&news, &pixels) {
                return found;
            }
            last = Some((news, pixels.first_chunk::<4>().copied()));
        }
    }

    /// Until the page's background is so.
    fn turns(&mut self, name: &str, colour: [u8; 3]) {
        self.wait(name, |news, pixels| {
            matches!(news, News::Picture { .. }).then_some(())?;
            let [blue, green, red, _] = *pixels.first_chunk()?;
            ([red, green, blue] == colour).then_some(())
        });
    }

    fn click(&mut self, x: f32, y: f32) {
        for what in [Mouse::Moved, Mouse::Pressed, Mouse::Released] {
            self.player.mouse(what, x, y).unwrap();
        }
    }

    fn key(&mut self, key: &str, held: Held) {
        self.player.key(key, true, held).unwrap();
        self.player.key(key, false, held).unwrap();
    }
}

/// One that runs.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Process {
    id: u32,
    /// What started it.
    parent: u32,
    /// When. Always 0 but on Windows, which soon gives an id to another program.
    since: u64,
    name: String,
}

/// All there are.
fn processes() -> Vec<Process> {
    let mut list = if cfg!(windows) {
        let mut list = Command::new("powershell");
        list.args(["-NoProfile", "-Command"]).arg(
            r#"Get-CimInstance Win32_Process | % { "$($_.ProcessId) $($_.ParentProcessId) $([long]$_.CreationDate.Ticks) $($_.Name)" }"#,
        );
        list
    } else {
        let mut list = Command::new("ps");
        list.args(["-eo", "pid=,ppid=,comm="]);
        list
    };
    let listed = String::from_utf8(list.output().unwrap().stdout).unwrap();
    let one = |line: &str| {
        let mut words = line.split_whitespace();
        let mut id = || words.next()?.parse().ok();
        let (id, parent) = (id()?, id()?);
        let since = if cfg!(windows) { words.next()?.parse().ok()? } else { 0 };
        Some(Process { id, parent, since, name: words.collect::<Vec<_>>().join(" ") })
    };
    listed.lines().filter_map(one).collect()
}

/// One, and all that it started.
fn family(of: u32) -> Vec<Process> {
    let all = processes();
    let mut found: Vec<_> = all.iter().filter(|one| one.id == of).cloned().collect();
    let mut at = 0;
    while let Some((parent, since)) = found.get(at).map(|one| (one.id, one.since)) {
        for one in &all {
            // What's older was started by another one, which had that id before.
            if one.parent == parent && one.since >= since && !found.contains(one) {
                found.push(one.clone());
            }
        }
        at += 1;
    }
    found
}

#[test]
fn a_page_is_drawn_and_used() {
    #[cfg(target_os = "linux")]
    let _screen = screen::start();
    let (port, referer) = site();
    let size = Size { width: 200, height: 100, scale: 1. };
    let address = format!("http://127.0.0.1:{port}/embed/x");
    let program = Path::new(env!("CARGO_BIN_EXE_voicaw-web"));
    // As the page is http: browsers don't tell such a one that somebody came from https.
    let from = "http://ours.example/";
    let (player, mut hearing) = Player::open_with(program, &address, from, size).unwrap();
    let (tell, news) = channel();
    let over = thread::spawn(move || {
        while let Ok(one) = hearing.hear() {
            let _ = tell.send(one);
        }
    });
    let mut shown = Shown { player, news };
    // Asked before it's there: it still comes.
    shown.player.ask_page("1").unwrap();
    shown.turns("page", [255, 0, 0]);
    assert_eq!(referer.recv().unwrap(), from);

    // The middle of the video, which moves.
    let mut seen = Vec::new();
    while seen.len() < 5 {
        let part = shown.wait("video", |news, pixels| {
            let News::Picture { width: 200, height: 100 } = news else { return None };
            Some(pixels[(50 * 200 + 120) * 4..][..60 * 4].to_vec())
        });
        if !seen.contains(&part) {
            seen.push(part);
        }
    }

    shown.player.focus(true).unwrap();
    shown.click(10., 10.);
    shown.turns("click", [0, 0, 255]);
    shown.key("k", Held::default());
    shown.turns("key", [0, 255, 0]);
    shown.key("left", Held { shift: true, ..Held::default() });
    shown.turns("arrow", [255, 255, 255]);
    shown.click(10., 90.);
    let link = |news: &News, _: &[u8]| match news {
        News::Link(address) => Some(address.clone()),
        _ => None,
    };
    assert_eq!(shown.wait("link", link), "https://elsewhere.example/a");

    // Told what to do, and asked.
    shown.player.run("turn('#f0f')").unwrap();
    shown.turns("script", [255, 0, 255]);
    let answer = |news: &News, _: &[u8]| match news {
        News::Answer(json) => Some(json.clone()),
        _ => None,
    };
    let asked = "[innerWidth, !document.querySelector('video').paused]";
    shown.player.ask_page(asked).unwrap();
    assert_eq!(shown.wait("answer", answer), "[200,true]");
    shown.player.ask_page("nobody.knows").unwrap();
    assert_eq!(shown.wait("answer to nonsense", answer), "null");

    // Twice as large, as on a screen with small pixels: the page is the same.
    shown.player.resize(Size { width: 400, height: 200, scale: 2. }).unwrap();
    shown.wait("larger picture", |news, _| {
        (*news == News::Picture { width: 400, height: 200 }).then_some(())
    });
    shown.key("f", Held::default());
    shown.wait("full screen", |news, _| (*news == News::FullScreen(true)).then_some(()));
    shown.turns("full screen's colour", [255, 255, 0]);
    shown.player.leave_full_screen().unwrap();
    shown.wait("leaving it", |news, _| (*news == News::FullScreen(false)).then_some(()));
    shown.turns("the colour after it", [0, 0, 0]);

    // It takes the web view's own processes with it.
    let its = family(shown.player.process());
    assert!(its.len() >= 3, "{its:?}");
    drop(shown);
    over.join().unwrap();
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let is_same = |one: &Process, it: &Process| (one.id, one.since) == (it.id, it.since);
        let is_its = |one: &Process| its.iter().any(|it| is_same(one, it));
        let left: Vec<_> = processes().into_iter().filter(is_its).collect();
        if left.is_empty() {
            break;
        }
        assert!(Instant::now() < until, "some are left: {left:?}, of {its:?}");
        thread::sleep(Duration::from_millis(50));
    }
}
