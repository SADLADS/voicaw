//! Sharing a window that a copy of this test shows, on real Windows: its colours, its size, and its end.
#![cfg(windows)]
#![allow(clippy::unwrap_used, unsafe_code)]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use voicaw_screen::{
    Id, Look, Picture, Quality, Sharing, Source, Unhooked, can_look_into_games, looks, sources,
};
use windows::Win32::Foundation::{COLORREF, HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION, D3D11CreateDeviceAndSwapChain, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_MODE_DESC, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, GetDC, HBRUSH, ReleaseDC, SetPixel};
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

fn opened(name: &str, brush: HBRUSH) -> HWND {
    let class = w!("voicaw.test");
    let about = WNDCLASSW {
        lpfnWndProc: Some(received),
        lpszClassName: class,
        hbrBackground: brush,
        ..Default::default()
    };
    unsafe { RegisterClassW(&about) };
    let (style, title) = (WS_POPUP | WS_VISIBLE, HSTRING::from(name));
    unsafe {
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
    .unwrap()
}

#[test]
#[ignore = "only started by the other, to be looked at"]
fn shows() {
    let name = std::env::var("SHOWS").unwrap();
    let [red, green, blue] = COLOUR.map(u32::from);
    let window =
        opened(&name, unsafe { CreateSolidBrush(COLORREF(red | green << 8 | blue << 16)) });
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(30) {
        if is_closed() {
            return;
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

/// Does what windows are told to.
fn is_closed() -> bool {
    let mut message = MSG::default();
    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        // Closed: Windows has taken it away already.
        if message.message == WM_CLOSE {
            return true;
        }
        unsafe { DispatchMessageW(&message) };
    }
    false
}

/// A game: what it draws is larger than its window, so that they can be told apart. `LIGHT` has it draw light itself, as for
/// screens with more of it.
#[test]
#[ignore = "only started by the other, to be looked at"]
fn plays() {
    let window = opened(&std::env::var("SHOWS").unwrap(), HBRUSH::default());
    let is_light = std::env::var_os("LIGHT").is_some();
    let about = DXGI_SWAP_CHAIN_DESC {
        BufferDesc: DXGI_MODE_DESC {
            Width: 1280,
            Height: 720,
            Format: if is_light {
                DXGI_FORMAT_R16G16B16A16_FLOAT
            } else {
                DXGI_FORMAT_R8G8B8A8_UNORM
            },
            ..Default::default()
        },
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        OutputWindow: window,
        Windowed: true.into(),
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        ..Default::default()
    };
    let (mut chain, mut device, mut context) = (None, None, None);
    let begun = [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP].into_iter().any(|with| {
        unsafe {
            D3D11CreateDeviceAndSwapChain(
                None,
                with,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG::default(),
                None,
                D3D11_SDK_VERSION,
                Some(&about),
                Some(&mut chain),
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .is_ok()
    });
    assert!(begun);
    let (chain, device, context) = (chain.unwrap(), device.unwrap(), context.unwrap());
    let [red, green, blue] = COLOUR.map(|it| {
        let shown = f32::from(it) / 255.;
        if is_light { ((shown + 0.055) / 1.055).powf(2.4) } else { shown }
    });
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(60) && !is_closed() {
        let mut target = None;
        unsafe {
            let drawn: ID3D11Texture2D = chain.GetBuffer(0).unwrap();
            device.CreateRenderTargetView(&drawn, None, Some(&mut target)).unwrap();
            context.ClearRenderTargetView(target.as_ref().unwrap(), &[red, green, blue, 1.]);
            chain.Present(1, DXGI_PRESENT::default()).unwrap();
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// Another program that shows a window, and that window.
fn started(test: &str, name: &str, is_light: bool) -> (Child, Source) {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", test, "--ignored"]).env("SHOWS", name);
    if is_light {
        command.env("LIGHT", "1");
    }
    let mut other = command.spawn().unwrap();
    let until = Instant::now() + SOON;
    while Instant::now() < until {
        if let Some(source) = sources().into_iter().find(|source| source.name == name) {
            return (other, source);
        }
    }
    let _ = other.kill();
    let _ = other.wait();
    panic!("{name} isn't there: {:#?}", sources());
}

fn share_game(source: &Source, files: PathBuf) -> (Sharing, Receiver<Seen>, Receiver<Unhooked>) {
    let Id::Window(window) = source.id else { panic!("{source:?}") };
    let ((see, seen), (tell, told)) = (channel(), channel());
    let on_picture = move |picture: Picture<'_>| see.send(look(picture)).unwrap_or_default();
    let on_trouble = move |why| tell.send(why).unwrap_or_default();
    let quality = Quality { height: None, per_second: 30 };
    let sharing = Sharing::start_game(window, files, quality, on_picture, on_trouble).unwrap();
    (sharing, seen, told)
}

/// With the real helper and OBS's files, where there are any.
#[test]
fn shares_what_a_game_draws() {
    let Some(files) = std::env::var_os("VOICAW_GAME_CAPTURE").map(PathBuf::from) else { return };
    assert!(can_look_into_games(&files));
    for is_light in [false, true] {
        let name = format!("Played by {} {is_light}", std::process::id());
        let (mut game, source) = started("plays", &name, is_light);
        let (_sharing, seen, told) = share_game(&source, files.clone());
        // The hook takes a moment, and its window is shared until then.
        let until = Instant::now() + Duration::from_secs(40);
        let drawn = loop {
            let left = until.saturating_duration_since(Instant::now());
            let seen = seen.recv_timeout(left);
            let Ok(seen) = seen else { panic!("only its window: {:?}", told.try_recv()) };
            if seen.size == (1280, 720) {
                break seen;
            }
            assert_eq!(seen.size, (640, 480));
        };
        assert!(is_right(drawn.middle) && is_right(drawn.corner), "{is_light}: {drawn:?}");
        std::thread::sleep(Duration::from_secs(2));
        let count = seen.try_iter().filter(|it| it.size == (1280, 720)).count();
        assert!((40..=64).contains(&count), "{count} in 2 seconds");

        // It's closed, and nothing's wrong.
        game.kill().unwrap();
        game.wait().unwrap();
        while seen.recv_timeout(SOON).is_ok() {
            assert!(Instant::now() < until, "it goes on without the game");
        }
        assert!(told.try_recv().is_err());
    }
}

#[test]
fn shares_a_games_window_if_it_must() {
    let name = format!("Kept by {}", std::process::id());
    let (mut other, source) = started("shows", &name, false);
    let nowhere = std::env::temp_dir().join("voicaw-nowhere");
    assert!(!can_look_into_games(&nowhere));
    let (sharing, seen, told) = share_game(&source, nowhere);
    assert_eq!(told.recv_timeout(SOON), Ok(Unhooked::Failed));
    first(&seen, (640, 480));
    drop(sharing);
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn shares_a_window_until_its_closed() {
    let name = format!("Shared by {}", std::process::id());
    let (mut other, source) = started("shows", &name, false);
    assert!(matches!(sources()[0].id, Id::Screen(_)));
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
