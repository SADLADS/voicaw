//! Sharing a window that a copy of this test shows, on real Windows: its colours, its size, and its end.
#![cfg(windows)]
#![allow(clippy::unwrap_used, unsafe_code)]

use std::process::Command;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use voicaw_screen::{Id, Look, Picture, Quality, Sharing, Source, looks, sources};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, GetDC, ReleaseDC, SetPixel};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
    RegisterClassW, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, WM_CLOSE, WNDCLASSW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};
use windows::core::{HSTRING, w};

const SOON: Duration = Duration::from_secs(5);
/// Red, green, blue. And what that is in a picture.
const COLOUR: [u8; 3] = [200, 60, 30];
const AS_SENT: [u8; 3] = [101, 94, 192];

extern "system" fn received(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}

#[test]
#[ignore = "only started by the other, to be looked at"]
fn shows() {
    let name = std::env::var("SHOWS").unwrap();
    let [red, green, blue] = COLOUR.map(u32::from);
    let class = w!("voicaw.test");
    let about = WNDCLASSW {
        lpfnWndProc: Some(received),
        lpszClassName: class,
        hbrBackground: unsafe { CreateSolidBrush(COLORREF(red | green << 8 | blue << 16)) },
        ..Default::default()
    };
    unsafe { RegisterClassW(&about) };
    let (style, title) = (WS_POPUP | WS_VISIBLE, HSTRING::from(name));
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            class,
            &title,
            style,
            50,
            50,
            640,
            480,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(30) {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // Closed: Windows has taken it away already.
            if message.message == WM_CLOSE {
                return;
            }
            unsafe { DispatchMessageW(&message) };
        }
        // Something changes all the time, in a corner.
        unsafe {
            let drawing = GetDC(Some(window));
            SetPixel(drawing, 0, 0, COLORREF(from.elapsed().as_millis() as u32 & 0xff));
            ReleaseDC(Some(window), drawing);
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    size: (u32, u32),
    /// The middle's, and the bottom right corner's.
    middle: [u8; 3],
    corner: [u8; 3],
}

fn look(picture: Picture<'_>) -> Seen {
    let at = |x: u32, y: u32| {
        let (x, y) = (x as usize, y as usize);
        let colour = y / 2 * picture.colour_row + x / 2 * 2;
        [
            picture.brightness[y * picture.brightness_row + x],
            picture.colour[colour],
            picture.colour[colour + 1],
        ]
    };
    let (width, height) = (picture.width, picture.height);
    Seen {
        size: (width, height),
        middle: at(width / 2, height / 2),
        corner: at(width - 1, height - 1),
    }
}

fn is_right(colour: [u8; 3]) -> bool {
    colour.iter().zip(AS_SENT).all(|(seen, right)| seen.abs_diff(right) <= 2)
}

fn share(source: &Source, height: Option<u32>, per_second: u32) -> (Sharing, Receiver<Seen>) {
    let (see, seen) = channel();
    let on_picture = move |picture: Picture<'_>| see.send(look(picture)).unwrap_or_default();
    let quality = Quality { height, per_second };
    (Sharing::start(source.id, quality, on_picture).unwrap(), seen)
}

/// The first picture of that size, which has to be the right colour.
fn first(seen: &Receiver<Seen>, size: (u32, u32)) -> Seen {
    let until = Instant::now() + SOON;
    let mut last = None;
    while Instant::now() < until {
        match seen.recv_timeout(SOON) {
            Ok(seen) if seen.size == size && is_right(seen.middle) => return seen,
            Ok(seen) => last = Some(seen),
            Err(_) => break,
        }
    }
    panic!("no picture of {size:?}, the last was {last:?}");
}

#[test]
fn shares_a_window_until_its_closed() {
    let name = format!("Shared by {}", std::process::id());
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "shows", "--ignored"])
        .env("SHOWS", &name)
        .spawn()
        .unwrap();
    let until = Instant::now() + SOON;
    let source = loop {
        let there = sources();
        assert!(matches!(there[0].id, Id::Screen(_)), "{there:#?}");
        if let Some(source) = there.iter().find(|source| source.name == name) {
            break source.clone();
        }
        assert!(Instant::now() < until, "{there:#?}");
    };
    assert_eq!(source.process, other.id());
    let Id::Window(window) = source.id else { panic!("{source:?}") };
    let window = HWND(window as *mut _);

    let there = [sources()[0].id, source.id, Id::Window(0x7fff_fff0)];
    let seen = looks(&there);
    let [screen, its, gone] = &seen[..] else { panic!("{seen:?}") };
    assert!(screen.picture.as_ref().is_some_and(|it| it.width <= 384 && it.height <= 216));
    let picture = its.picture.as_ref().unwrap();
    assert_eq!((picture.width, picture.height), (288, 216));
    let middle = &picture.pixels[(108 * 288 + 144) * 4..][..4];
    let right = [COLOUR[2], COLOUR[1], COLOUR[0], 255];
    assert!(middle.iter().zip(right).all(|(seen, it)| seen.abs_diff(it) <= 2), "{middle:?}");
    assert_eq!(gone, &Look::default());

    let (sharing, seen) = share(&source, None, 60);
    let whole = first(&seen, (640, 480));
    assert!(is_right(whole.corner), "{whole:?}");
    drop(sharing);
    while seen.try_recv().is_ok() {}
    assert_eq!(seen.recv_timeout(Duration::from_millis(100)), Err(RecvTimeoutError::Disconnected));

    // Half the size, and no more often than asked.
    let (_sharing, seen) = share(&source, Some(240), 15);
    assert!(is_right(first(&seen, (320, 240)).corner));
    std::thread::sleep(Duration::from_secs(2));
    let count = seen.try_iter().count();
    assert!((20..=32).contains(&count), "{count} in 2 seconds");

    let (across, down) = (900, 300);
    unsafe { SetWindowPos(window, None, 0, 0, across, down, SWP_NOMOVE | SWP_NOZORDER) }.unwrap();
    assert!(is_right(first(&seen, (426, 142)).corner));

    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    other.wait().unwrap();
    let until = Instant::now() + SOON;
    while seen.recv_timeout(SOON).is_ok() {
        assert!(Instant::now() < until, "it goes on without the window");
    }
}
