//! Another site's player (YouTube's), in the page like any picture: `voicaw_web` draws it in a process of its own, only
//! while there's one. Full screen it's in a window of its own, over everything.

use std::cell::Cell;
use std::io;
use std::sync::{Arc, mpsc};
use std::thread;

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    AnyWindowHandle, App, Bounds, Context, Corners, CursorStyle, DispatchPhase, Div, Entity,
    EventEmitter, FocusHandle, Focusable, Hitbox, HitboxBehavior, KeyDownEvent, KeyUpEvent,
    Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    RenderImage, Role, SharedString, Stateful, Subscription, Window, WindowBounds, WindowOptions,
    canvas, div, prelude::*,
};
use voicaw_web::{Held, Mouse, News, Player, Size};

use crate::ui;

/// The site it's told it's in, as today's app does: YouTube plays nothing without one.
const REFERER: &str = "https://app.voicaw.com/";

/// Where YouTube's players are. `compare/playing.mjs` has one of its own.
pub fn youtube_site() -> String {
    #[cfg(feature = "drive")]
    if let Ok(site) = std::env::var("PLAYERS") {
        return site;
    }
    "https://www.youtube-nocookie.com".into()
}

pub enum Told {
    /// Something in it leads elsewhere: `http` or `https`.
    Link(String),
    /// There's no web view on this computer.
    Unavailable,
    /// What it answered to [`WebPlayer::ask_page`], as JSON.
    Answer(String),
    /// It's over, whatever it was.
    Over,
}

type Does = Box<dyn FnOnce(&mut Player) -> io::Result<()> + Send>;

pub struct WebPlayer {
    label: SharedString,
    address: String,
    /// None until its size is known. The process ends with this.
    process: Option<mpsc::Sender<Does>>,
    size: Option<Size>,
    picture: Option<Arc<RenderImage>>,
    /// The newest picture hasn't been drawn, so no other was asked for. One that's scrolled away costs less.
    is_fresh: Cell<bool>,
    focus: FocusHandle,
    is_focused: bool,
    is_over: Cell<bool>,
    /// It's told what to do ([`Self::run`]), and can't be used itself.
    is_steered: bool,
    /// Its upper corners.
    round: Cell<Pixels>,
    /// The mouse was pressed on it, and is held.
    is_held: bool,
    is_full: bool,
    /// Its window then, once it's open.
    full: Option<AnyWindowHandle>,
    _focus: [Subscription; 2],
}

impl EventEmitter<Told> for WebPlayer {}

impl Focusable for WebPlayer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl WebPlayer {
    pub fn new(
        address: String,
        label: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let focuses = [
            cx.on_focus(&focus, window, |this, _, _| this.set_focus(true)),
            cx.on_blur(&focus, window, |this, _, _| this.set_focus(false)),
        ];
        cx.on_release(|this, cx| {
            if let Some(picture) = this.picture.take() {
                cx.drop_image(picture, None);
            }
            this.close_full(cx);
        })
        .detach();
        Self {
            label,
            address,
            process: None,
            size: None,
            picture: None,
            is_fresh: Cell::new(false),
            focus,
            is_focused: false,
            is_over: Cell::new(false),
            is_steered: false,
            round: Cell::default(),
            is_held: false,
            is_full: false,
            full: None,
            _focus: focuses,
        }
    }

    pub fn steered(mut self, round: Pixels) -> Self {
        self.is_steered = true;
        self.round.set(round);
        self
    }

    pub fn set_round(&self, round: Pixels) {
        self.round.set(round);
    }

    /// Opens it although it isn't drawn anywhere yet: it's to be heard.
    pub fn begin(&mut self, cx: &mut Context<Self>) {
        if self.size.is_none() {
            let size = Size { width: 640, height: 360, scale: 1. };
            self.size = Some(size);
            self.start(size, cx);
        }
    }

    /// Has the page do something.
    pub fn run(&self, script: String) {
        self.ask(move |player| player.run(&script));
    }

    /// Has the page work something out: [`Told::Answer`] follows.
    pub fn ask_page(&self, script: &'static str) {
        self.ask(move |player| player.ask_page(script));
    }

    fn set_focus(&mut self, is_focused: bool) {
        self.is_focused = is_focused;
        // Another window has it then, and it's still used.
        if !self.is_full {
            self.ask(move |player| player.focus(is_focused));
        }
    }

    fn ask(&self, does: impl FnOnce(&mut Player) -> io::Result<()> + Send + 'static) {
        if let Some(process) = &self.process {
            // Fails only if it's over, which is heard of.
            let _ = process.send(Box::new(does));
        }
    }

    fn start(&mut self, size: Size, cx: &mut Context<Self>) {
        let (process, asked) = mpsc::channel::<Does>();
        let (tell, mut news) = unbounded();
        let address = self.address.clone();
        // Starting it and talking to it may take a moment.
        thread::spawn(move || {
            let Ok((mut player, mut hearing)) = Player::open(&address, REFERER, size) else {
                return;
            };
            thread::spawn(move || {
                while let Ok(one) = hearing.hear() {
                    if tell.unbounded_send(one).is_err() {
                        break;
                    }
                }
            });
            for does in asked {
                if does(&mut player).is_err() {
                    break;
                }
            }
        });
        self.process = Some(process);
        if self.is_focused {
            self.ask(|player| player.focus(true));
        }
        cx.spawn(async move |this, cx| {
            while let Some((news, pixels)) = news.next().await {
                if this.update(cx, |this, cx| this.hear(news, pixels, cx)).is_err() {
                    return;
                }
            }
            // It's gone too, perhaps.
            let _ = this.update(cx, |this, cx| {
                this.process = None;
                this.close_full(cx);
                cx.emit(Told::Over);
            });
        })
        .detach();
    }

    fn hear(&mut self, news: News, pixels: Vec<u8>, cx: &mut Context<Self>) {
        match news {
            News::Picture { width, height } => {
                let Some(image) = ui::image(pixels, width.into(), height.into()) else { return };
                if let Some(old) = self.picture.replace(image) {
                    // There are many.
                    cx.drop_image(old, None);
                }
                self.is_fresh.set(true);
                cx.notify();
            }
            News::Link(address) => cx.emit(Told::Link(address)),
            News::Answer(json) => cx.emit(Told::Answer(json)),
            News::FullScreen(true) => self.open_full(cx),
            News::FullScreen(false) => {
                self.close_full(cx);
                cx.notify();
            }
            News::Unavailable(_) => cx.emit(Told::Unavailable),
        }
    }

    fn open_full(&mut self, cx: &mut Context<Self>) {
        if self.is_full {
            return;
        }
        let screen = cx.active_window().and_then(|window| {
            window.update(cx, |_, window, cx| window.display(cx)).ok().flatten()
        });
        let Some(screen) = screen.or_else(|| cx.primary_display()) else {
            return self.ask(Player::leave_full_screen);
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Fullscreen(screen.bounds())),
            display_id: Some(screen.id()),
            titlebar: None,
            ..WindowOptions::default()
        };
        let player = cx.entity();
        let opened = cx.open_window(options, |window, cx| {
            window.focus(&player.focus_handle(cx), cx);
            // Closed by the desktop, it isn't full screen any more either.
            let closed = player.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                let _ = closed.update(cx, |this, _| this.ask(Player::leave_full_screen));
                false
            });
            cx.new(|cx| {
                cx.observe(&player, |_, _, cx| cx.notify()).detach();
                Full(player)
            })
        });
        self.is_full = true;
        cx.spawn(async move |this, cx| {
            let window = opened.await;
            // It may have been left before it was there, or be over.
            let is_wanted = this.update(cx, |this, _| match &window {
                Ok(window) if this.is_full => {
                    this.full = Some((*window).into());
                    this.ask(|player| player.focus(true));
                    true
                }
                Ok(_) => false,
                Err(_) => {
                    this.ask(Player::leave_full_screen);
                    false
                }
            });
            if let Ok(window) = window
                && !is_wanted.unwrap_or(false)
            {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
        cx.notify();
    }

    fn close_full(&mut self, cx: &mut App) {
        self.is_full = false;
        if let Some(window) = self.full.take() {
            // Not while it's being drawn. It may be closed already.
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            });
        }
        // The size it has in the page is asked for when that's drawn.
    }

    fn fit(&mut self, bounds: Bounds<Pixels>, density: f32, cx: &mut Context<Self>) {
        let pixels = |length: Pixels| (f32::from(length) * density).round().clamp(1., 8192.) as u16;
        let (width, height) = (pixels(bounds.size.width), pixels(bounds.size.height));
        let size = Size { width, height, scale: density };
        if self.size.replace(size) == Some(size) {
            return;
        }
        if self.process.is_none() {
            self.start(size, cx);
        } else {
            self.ask(move |player| player.resize(size));
        }
    }

    fn mouse(&self, what: Mouse, at: Point<Pixels>, bounds: Bounds<Pixels>, density: f32) {
        let at = (at - bounds.origin).map(|it| f32::from(it) * density);
        self.ask(move |player| player.mouse(what, at.x, at.y));
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let Some(picture) = &self.picture else { return };
        // Fails only when the graphics card has no room: the next one may fit.
        let round = self.round.get();
        let corners = Corners { top_left: round, top_right: round, ..Corners::default() };
        let _ = window.paint_image(bounds, bounds, corners, picture.clone(), 0, false);
        if self.is_fresh.replace(false) {
            self.ask(Player::ask_next);
        }
    }

    /// The app's own keys stay the app's.
    fn is_its(key: &Keystroke) -> bool {
        let held = key.modifiers;
        key.key != "tab" && !(held.control || held.alt || held.platform || held.function)
    }

    fn key(&self, key: &Keystroke, is_down: bool) {
        let held = Held { shift: key.modifiers.shift, ..Held::default() };
        let name = key.key.clone();
        self.ask(move |player| player.key(&name, is_down, held));
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_full && event.keystroke.key == "escape" {
            self.ask(Player::leave_full_screen);
            cx.stop_propagation();
        } else if Self::is_its(&event.keystroke) && event.keystroke.key != "escape" {
            self.key(&event.keystroke, true);
            cx.stop_propagation();
        }
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if Self::is_its(&event.keystroke) && event.keystroke.key != "escape" {
            self.key(&event.keystroke, false);
            cx.stop_propagation();
        }
    }

    /// The player's picture, as large as the room it's given.
    fn picture(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (fitted, painted) = (cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                let density = window.scale_factor();
                fitted.update(cx, |this, cx| this.fit(bounds, density, cx));
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, cx| {
                painted.read(cx).paint(bounds, window);
                if painted.read(cx).is_steered {
                    return;
                }
                window.set_cursor_style(CursorStyle::Arrow, &hitbox);
                listen(&painted, bounds, hitbox, window);
            },
        )
        .size_full()
    }

    /// Where it is, in the page or over the screen: it has the keys in both windows, whichever the desktop gives them to.
    fn around(&self, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("web-player")
            .role(Role::Group)
            .aria_label(self.label.clone())
            .track_focus(&self.focus.clone().tab_stop(true))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .size_full()
            .bg(gpui::black())
    }
}

/// Gives the page the mouse: while a button's held wherever it goes, as when its slider is dragged.
fn listen(player: &Entity<WebPlayer>, bounds: Bounds<Pixels>, hitbox: Hitbox, window: &mut Window) {
    let (this, area) = (player.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !area.is_hovered(window)
        {
            return;
        }
        let density = window.scale_factor();
        window.focus(&this.read(cx).focus.clone(), cx);
        window.prevent_default();
        cx.stop_propagation();
        this.update(cx, |this, _| {
            this.is_held = true;
            this.mouse(Mouse::Pressed, event.position, bounds, density);
        });
    });
    let (this, area) = (player.clone(), hitbox);
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let is_over = area.is_hovered(window);
        let this = this.read(cx);
        if is_over || this.is_held {
            this.mouse(Mouse::Moved, event.position, bounds, window.scale_factor());
        } else if this.is_over.get() {
            this.mouse(Mouse::Left, event.position, bounds, window.scale_factor());
        }
        this.is_over.set(is_over);
    });
    let this = player.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && event.button == MouseButton::Left
            && this.read(cx).is_held
        {
            let density = window.scale_factor();
            this.update(cx, |this, _| {
                this.is_held = false;
                this.mouse(Mouse::Released, event.position, bounds, density);
            });
        }
    });
}

/// In the page.
impl Render for WebPlayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_steered {
            return div().size_full().child(self.picture(cx)).into_any_element();
        }
        // Black while it's somewhere else.
        let picture = (!self.is_full).then(|| self.picture(cx));
        self.around(cx).children(picture).into_any_element()
    }
}

struct Full(Entity<WebPlayer>);

impl Render for Full {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.0.update(cx, |it, cx| it.around(cx).child(it.picture(cx)));
        div().size_full().bg(gpui::black()).child(shown)
    }
}
