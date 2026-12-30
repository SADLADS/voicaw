//! What there is around the window: it can be closed and the app goes on in the tray, starting it again opens
//! it, and it can start without one.

use std::env;
use std::path::PathBuf;

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    AnyWindowHandle, App, Bounds, Context, Entity, Global, SharedString, TitlebarOptions, Window,
    WindowBounds, WindowDecorations, WindowOptions, point, prelude::*, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use voicaw_client::settings::Place;
use voicaw_desktop::awake::Awake;
use voicaw_desktop::only::Only;
use voicaw_desktop::tray::{Asked, SystemWindow, Tray, Unread, Words};

use crate::bench;
use crate::frame::{Frame, Page};
use crate::look::{self, Looks};

/// Given when it's started with the computer.
pub const HIDDEN: &str = "--hidden";
/// What the system knows it by: its .desktop file on Linux, its AppUserModelID on Windows.
pub const ID: &str = if cfg!(windows) { "com.voicaw.app" } else { "voicaw" };
pub const NAME: &str = "Voicaw";

/// What the system's told of it.
pub(crate) fn app() -> voicaw_desktop::App {
    voicaw_desktop::App { id: ID.into(), name: NAME.into() }
}

/// The screen stays on until it's dropped. `why`: for the person, where the system lists what keeps it on.
pub(crate) fn keep_awake(why: SharedString) -> Awake {
    Awake::keep(&app(), &voicaw_desktop::Place::Desktop, why.into())
}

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

pub struct Shell {
    /// It stays as it is while there's no window.
    page: Page,
    window: Seen,
    tray: Option<Tray>,
    close_to_tray: bool,
    _only: Option<Only>,
}

enum Seen {
    Closed,
    Opening,
    Open(AnyWindowHandle),
}

struct Running(Entity<Shell>);

impl Global for Running {}

impl Shell {
    /// Opens the window, unless it's to start `hidden`. It goes on until it's told to quit.
    pub fn start(page: Page, only: Option<Only>, hidden: bool, cx: &mut App) {
        let (ask, mut asks) = unbounded();
        if let Some(only) = &only {
            let ask = ask.clone();
            // Without it, starting it again does nothing.
            let _ = only.listen(move |token| drop(ask.unbounded_send(Asked::Open(token))));
        }
        cx.set_app_identity(ID, NAME);
        look::check_motion(cx);
        let words = Words { open: "Open Voicaw".into(), quit: "Quit Voicaw".into() };
        let tray = Tray::new(app(), words, move |asked| drop(ask.unbounded_send(asked))).ok();
        let close_to_tray = !in_gaming_mode();
        let window = Seen::Closed;
        let shell = cx.new(|_| Self { page, window, tray, close_to_tray, _only: only });
        cx.set_global(Running(shell.clone()));
        cx.set_quit_mode(gpui::QuitMode::Explicit);
        cx.on_window_closed(|cx, closed| {
            Self::update(cx, |shell, cx| shell.closed(closed, cx));
        })
        .detach();
        cx.on_app_quit(|cx| {
            let mut window = None;
            Self::update(cx, |shell, _| {
                // Its icon goes before the app does.
                shell.tray = None;
                if let Seen::Open(open) = shell.window {
                    window = Some(open);
                }
            });
            if let Some(window) = window {
                let _ = window.update(cx, |_, window, cx| remember(window, cx));
            }
            look::save(cx)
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
        cx.global::<Running>().0.clone().update(cx, change);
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
        let options = WindowOptions {
            window_bounds: Some(place(cx)),
            window_min_size: Some(size(px(480.), px(400.))),
            app_id: Some(ID.into()),
            // A video goes on smoothly while another window's used, and nothing's drawn without a reason anyway.
            inactive_frame_interval: None,
            // Ours (title_bar.rs) in the place of the system's.
            titlebar: Some(TitlebarOptions {
                title: Some(NAME.into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            ..Default::default()
        };
        let page = self.page.clone();
        let window = cx.open_window(options, |window, cx| {
            window.on_next_frame(|_, _| bench::mark("first-frame"));
            window.on_window_should_close(cx, |window, cx| {
                remember(window, cx);
                true
            });
            cx.new(|cx| {
                cx.observe_window_activation(window, |_, window, cx| {
                    if window.is_window_active() {
                        look::check_motion(cx);
                    }
                })
                .detach();
                Frame::new(page, window, cx)
            })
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

    /// As the system's own button would.
    pub fn close(window: &mut Window, cx: &mut App) {
        remember(window, cx);
        window.remove_window();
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

/// The next one opens where this one was.
fn remember(window: &Window, cx: &mut App) {
    let (at, is_maximised) = match window.window_bounds() {
        WindowBounds::Windowed(at) | WindowBounds::Fullscreen(at) => (at, false),
        WindowBounds::Maximized(at) => (at, true),
    };
    let [x, y, width, height] =
        [at.origin.x, at.origin.y, at.size.width, at.size.height].map(f32::from);
    let place = Place { x, y, width, height, is_maximised };
    cx.change_settings(|settings| settings.window = Some(place));
}

/// Where it was, if there's still a screen there, else as big as it was.
fn place(cx: &App) -> WindowBounds {
    let first = first_place(cx);
    let Some(was) = cx.settings().window.filter(|was| was.width > 0. && was.height > 0.) else {
        return WindowBounds::Windowed(first);
    };
    let at = Bounds::new(point(px(was.x), px(was.y)), size(px(was.width), px(was.height)));
    let is_seen = cx.displays().iter().any(|screen| screen.visible_bounds().intersects(&at));
    let at = if is_seen { at } else { Bounds::centered(None, at.size.min(&first.size), cx) };
    if was.is_maximised { WindowBounds::Maximized(at) } else { WindowBounds::Windowed(at) }
}

/// In the middle of the screen, and never bigger than it, or the title bar ends up above its top. Where the system
/// adds its own title bar after all, it goes above this, so there's room for one at each end.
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
