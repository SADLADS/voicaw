//! Voicaw: when a window is drawn. There was a timer that woke at the screen's refresh rate for as long as the
//! window could be seen, whether or not there was something to draw. Here it only runs while a frame is wanted, and
//! the first after a pause doesn't wait for it.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use calloop::{
    LoopHandle, RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use gpui::{FrameRequestSource, PlatformFrameSignal, RequestFrameOptions};
use gpui_util::ResultExt;
use x11rb::protocol::xproto;

use super::X11ClientStatePtr;

pub(crate) struct Frames {
    loop_handle: LoopHandle<'static, ()>,
    client: X11ClientStatePtr,
    x_window: xproto::Window,
    /// How long one is on the screen.
    rate: Cell<Option<Duration>>,
    visible: Cell<bool>,
    wanted: Cell<bool>,
    last: Cell<Option<Instant>>,
    timer: Cell<Option<RegistrationToken>>,
}

impl Frames {
    pub(crate) fn new(
        loop_handle: LoopHandle<'static, ()>,
        client: X11ClientStatePtr,
        x_window: xproto::Window,
    ) -> Rc<Self> {
        Rc::new(Self {
            loop_handle,
            client,
            x_window,
            rate: Cell::default(),
            visible: Cell::default(),
            wanted: Cell::default(),
            last: Cell::default(),
            timer: Cell::default(),
        })
    }

    pub(crate) fn has_rate(&self) -> bool {
        self.rate.get().is_some()
    }

    pub(crate) fn set_rate(&self, rate: Duration) {
        self.rate.set(Some(rate));
    }

    pub(crate) fn set_visible(self: &Rc<Self>, visible: bool) {
        self.visible.set(visible);
        self.start();
    }

    /// There's something to draw. Nothing of the client's or the window's state is needed, as this is called from
    /// anywhere.
    pub(crate) fn want(self: &Rc<Self>) {
        self.wanted.set(true);
        self.start();
    }

    /// The window is closed.
    pub(crate) fn stop(&self) {
        self.visible.set(false);
        if let Some(timer) = self.timer.take() {
            self.loop_handle.remove(timer);
        }
    }

    fn start(self: &Rc<Self>) {
        let Some(rate) = self.rate.get() else {
            return;
        };
        if self.timer.get().is_some() || !self.visible.get() || !self.wanted.get() {
            return;
        }
        let now = Instant::now();
        let first = self.last.get().map_or(now, |last| now.max(last + rate));
        let frames = Rc::downgrade(self);
        let timer = self
            .loop_handle
            .insert_source(Timer::from_deadline(first), move |at, (), _| {
                let Some(frames) = frames.upgrade() else {
                    return TimeoutAction::Drop;
                };
                frames.ask_for_one(at);
                if !frames.visible.get() || !frames.wanted.get() {
                    frames.timer.set(None);
                    return TimeoutAction::Drop;
                }
                // Take into account that some frames have been skipped
                let now = Instant::now();
                let mut next = at + rate;
                while next < now {
                    next += rate;
                }
                TimeoutAction::ToInstant(next)
            })
            .map_err(|error| anyhow::anyhow!("Failed to initialize window refresh timer: {error}"))
            .log_err();
        self.timer.set(timer);
    }

    fn ask_for_one(&self, at: Instant) {
        self.last.set(Some(at));
        let Some(client) = self.client.get_client() else {
            return;
        };
        let state = client.0.borrow();
        let xcb_connection = state.xcb_connection.clone();
        let window = state.windows.get(&self.x_window).map(|it| it.window_ptr());
        drop(state);
        // Before, as drawing can say that there's to be another.
        self.wanted.set(false);
        if let Some(window) = window {
            window.refresh(RequestFrameOptions {
                require_presentation: false,
                force_render: false,
                signal_at: PlatformFrameSignal::capture(|| at),
                signal_source: FrameRequestSource::LocalSchedule,
            });
        }
        client.process_x11_events(&xcb_connection).log_err();
    }
}
