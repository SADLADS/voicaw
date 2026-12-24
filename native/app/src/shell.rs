//! What there is around the window: it can be closed and the app goes on in the tray, starting it again opens
//! it, and it can start without one.

use std::env;
use std::path::PathBuf;

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    AnyWindowHandle, App, Bounds, Context, Entity, Global, Render, TitlebarOptions, Window,
    WindowBounds, WindowOptions, prelude::*, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use voicaw_desktop::only::Only;
use voicaw_desktop::tray::{Asked, SystemWindow, Tray, Unread, Words};

use crate::bench;

/// Given when it's started with the computer.
pub const HIDDEN: &str = "--hidden";
/// What the system knows it by: its .desktop file on Linux, its AppUserModelID on Windows.
const ID: &str = if cfg!(windows) { "com.voicaw.app" } else { "voicaw" };
const NAME: &str = "Voicaw";

/// Where the app keeps what's its own on this computer. None without a home.
pub fn folder() -> Option<PathBuf> {
    if cfg!(windows) {
        return Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join(NAME));
    }
    let given = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|it| it.is_absolute());
    given.or_else(|| Some(env::home_dir()?.join(".local/share"))).map(|data| data.join(ID))
}

/// Steam's Gaming Mode has no tray to come back from, and only counts a game as over once it's gone.
fn in_gaming_mode() -> bool {
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    cfg!(target_os = "linux")
        && (desktops.split(':').any(|desktop| desktop == "gamescope")
            || env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty()))
}

pub struct Shell<V> {
    /// It stays as it is while there's no window.
    page: Entity<V>,
    window: Seen,
    /// Where the last window was.
    place: Option<WindowBounds>,
    tray: Option<Tray>,
    close_to_tray: bool,
    _only: Option<Only>,
}

enum Seen {
    Closed,
    Opening,
    Open(AnyWindowHandle),
}

struct Running<V>(Entity<Shell<V>>);

impl<V: 'static> Global for Running<V> {}

impl<V: Render> Shell<V> {
    /// Opens the window, unless it's to start `hidden`. It goes on until it's told to quit.
    pub fn start(page: Entity<V>, only: Option<Only>, hidden: bool, cx: &mut App) {
        let (ask, mut asks) = unbounded();
        if let Some(only) = &only {
            let ask = ask.clone();
            // Without it, starting it again does nothing.
            let _ = only.listen(move |token| drop(ask.unbounded_send(Asked::Open(token))));
        }
        cx.set_app_identity(ID, NAME);
        let app = voicaw_desktop::App { id: ID.into(), name: NAME.into() };
        let words = Words { open: "Open Voicaw".into(), quit: "Quit Voicaw".into() };
        let tray = Tray::new(app, words, move |asked| drop(ask.unbounded_send(asked))).ok();
        let close_to_tray = !in_gaming_mode();
        let (window, place) = (Seen::Closed, None);
        let shell = cx.new(|_| Self { page, window, place, tray, close_to_tray, _only: only });
        cx.set_global(Running(shell.clone()));
        cx.set_quit_mode(gpui::QuitMode::Explicit);
        cx.on_window_closed(|cx, closed| {
            Self::update(cx, |shell, cx| shell.closed(closed, cx));
        })
        .detach();
        cx.on_app_quit(|cx| {
            // Its icon goes before the app does.
            Self::update(cx, |shell, _| shell.tray = None);
            async {}
        })
        .detach();
        shell.update(cx, |_, cx| {
            cx.spawn(async move |shell, cx| {
                while let Some(asked) = asks.next().await {
                    let done = shell.update(cx, |shell, cx| match asked {
                        Asked::Open(_) => shell.open(cx),
                        Asked::Quit => cx.quit(),
                    });
                    if done.is_err() {
                        return;
                    }
                }
            })
            .detach();
        });
        if !hidden {
            shell.update(cx, Self::open);
        }
    }

    fn update(cx: &mut App, change: impl FnOnce(&mut Self, &mut Context<Self>)) {
        cx.global::<Running<V>>().0.clone().update(cx, change);
    }

    pub fn set_unread(&self, unread: Unread) {
        if let Some(tray) = &self.tray {
            tray.set_unread(unread);
        }
    }

    /// Opens the window, or brings it to the front.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        match self.window {
            Seen::Closed => {}
            Seen::Opening => return,
            Seen::Open(window) => {
                // After this, as the window may want to look at the shell.
                return cx.defer(move |cx| {
                    // Fails when it's just being closed.
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                });
            }
        }
        self.window = Seen::Opening;
        let place = self.place.unwrap_or_else(|| WindowBounds::Windowed(first_place(cx)));
        let options = WindowOptions {
            window_bounds: Some(place),
            window_min_size: Some(size(px(480.), px(400.))),
            app_id: Some(ID.into()),
            // A video goes on smoothly while another window's used, and nothing's drawn without a reason anyway.
            inactive_frame_interval: None,
            titlebar: Some(TitlebarOptions { title: Some(NAME.into()), ..Default::default() }),
            ..Default::default()
        };
        let page = self.page.clone();
        let window = cx.open_window(options, |window, cx| {
            window.on_next_frame(|_, _| bench::mark("first-frame"));
            window.on_window_should_close(cx, |window, cx| {
                let place = window.window_bounds();
                Self::update(cx, |shell, _| shell.place = Some(place));
                true
            });
            page
        });
        cx.spawn(async move |shell, cx| {
            let window = window.await;
            shell.update(cx, |shell, cx| match window {
                Ok(window) => shell.opened(window.into(), cx),
                // Nothing to draw on, or with. Asked again, it tries again, if it can be asked.
                Err(_) => {
                    shell.window = Seen::Closed;
                    if shell.tray.is_none() {
                        cx.quit();
                    }
                }
            })
        })
        .detach();
    }

    fn opened(&mut self, window: AnyWindowHandle, cx: &mut Context<Self>) {
        self.window = Seen::Open(window);
        let system = window.update(cx, |_, window, _| {
            window.activate_window();
            system_window(window)
        });
        if let (Some(tray), Ok(window)) = (&self.tray, system) {
            tray.set_window(window);
        }
        cx.activate(true);
    }

    fn closed(&mut self, closed: gpui::WindowId, cx: &mut Context<Self>) {
        if !matches!(self.window, Seen::Open(window) if window.window_id() == closed) {
            return;
        }
        self.window = Seen::Closed;
        match &self.tray {
            Some(tray) if self.close_to_tray => tray.set_window(None),
            _ => cx.quit(),
        }
    }
}

/// In the middle of the screen, and never bigger than it, or the title bar ends up above its top. It's the
/// inside of the window: its title bar goes above it, so there's room for one at each end.
fn first_place(cx: &App) -> Bounds<gpui::Pixels> {
    const TITLE_BAR: f32 = 40.;
    let wanted = size(px(1280.), px(800.));
    let room = cx.primary_display().map_or(wanted, |display| {
        let screen = display.visible_bounds().size;
        size(screen.width, screen.height - px(2. * TITLE_BAR))
    });
    Bounds::centered(None, wanted.min(&room), cx)
}

pub(crate) fn system_window(window: &Window) -> Option<SystemWindow> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xcb(window) => Some(SystemWindow::X11(window.window.get())),
        #[cfg(windows)]
        RawWindowHandle::Win32(window) => Some(SystemWindow::Windows(window.hwnd.get())),
        // On Wayland a window's icon is its program's.
        _ => None,
    }
}
