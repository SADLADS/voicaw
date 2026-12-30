//! A page of our own in the other process, on a screen of its own (Xvfb).
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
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

struct Ended(Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Its port, and the Referer the page was asked for with.
fn site() -> (u16, Receiver<String>) {
    let video = concat!(env!("CARGO_MANIFEST_DIR"), "/../decoder/tests/samples/vp8.webm");
    let video = std::fs::read(video).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tell, referer) = channel();
    thread::spawn(move || {
        for mut client in listener.incoming().flatten() {
            let mut lines =
                BufReader::new(client.try_clone().unwrap()).lines().map_while(Result::ok);
            let first = lines.next().unwrap_or_default();
            let lines = lines.take_while(|line| !line.is_empty()).collect::<Vec<_>>();
            let (kind, body) = if first.contains("video.webm") {
                ("video/webm", &video[..])
            } else {
                let from = lines.iter().find_map(|line| line.strip_prefix("Referer: "));
                let _ = tell.send(from.unwrap_or_default().into());
                ("text/html", PAGE.as_bytes())
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = client.write_all(head.as_bytes()).and_then(|()| client.write_all(body));
        }
    });
    (port, referer)
}

struct Shown {
    player: Player,
    news: Receiver<(News, Vec<u8>)>,
}

impl Shown {
    /// The first news that `is` wanted.
    fn wait<T>(&mut self, what: &str, is: impl Fn(&News, &[u8]) -> Option<T>) -> T {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let (news, pixels) =
                self.news.recv_timeout(left).unwrap_or_else(|_| panic!("no {what}"));
            assert_ne!(news, News::Unavailable, "WebKitGTK isn't installed (libwebkit2gtk-4.1-0)");
            if matches!(news, News::Picture { .. }) {
                self.player.ask_next().unwrap();
            }
            if let Some(found) = is(&news, &pixels) {
                return found;
            }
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

fn children(of: u32) -> Vec<u32> {
    let listed = Command::new("ps").args(["-eo", "pid=,ppid="]).output().unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    let all = listed.lines().filter_map(|line| {
        let mut both = line.split_whitespace().map(|one| one.parse::<u32>().unwrap());
        Some((both.next()?, both.next()?))
    });
    let all = all.collect::<Vec<_>>();
    let mut found = vec![of];
    let mut at = 0;
    while let Some(parent) = found.get(at).copied() {
        found.extend(all.iter().filter(|(_, its)| *its == parent).map(|(id, _)| id));
        at += 1;
    }
    found
}

#[test]
fn a_page_is_drawn_and_used() {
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

    let (port, referer) = site();
    let size = Size { width: 200, height: 100, scale: 1. };
    let address = format!("http://127.0.0.1:{port}/embed/x");
    let program = Path::new(env!("CARGO_BIN_EXE_voicaw-web"));
    let (player, mut hearing) =
        Player::open_with(program, &address, "https://ours.example/", size).unwrap();
    let (tell, news) = channel();
    let over = thread::spawn(move || {
        while let Ok(one) = hearing.hear() {
            let _ = tell.send(one);
        }
    });
    let mut shown = Shown { player, news };
    shown.turns("page", [255, 0, 0]);
    assert_eq!(referer.recv().unwrap(), "https://ours.example/");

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

    // It takes WebKit's own processes with it.
    let processes = children(shown.player.process());
    assert!(processes.len() >= 3, "{processes:?}");
    drop(shown);
    over.join().unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let is_there = |id: &u32| Path::new(&format!("/proc/{id}")).exists();
    while processes.iter().any(is_there) {
        assert!(Instant::now() < until, "some are left");
        thread::sleep(Duration::from_millis(50));
    }
}
