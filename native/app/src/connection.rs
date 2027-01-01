//! Whether the server can be reached, for everything on screen to know, and the strip that says it can't
//! (`components/ConnectionStrip.jsx`).

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, App, AppContext, Context, Entity, EventEmitter, Global, Render, Role,
    SharedString, Subscription, Task, Window, div, ease_in_out, prelude::*, px,
};
use voicaw_client::server::{Live, Presence, Reach, Server, Socket};
use voicaw_client::theme::TEXT_MD;

use crate::button::{Button, Kind, Size};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::colour;

/// How long it has to last: one that's back in a moment needn't flash the strip.
const SHOWN_AFTER: Duration = Duration::from_secs(2);
const COUNTS_EVERY: Duration = Duration::from_millis(500);
/// While requests have no answer, though the connection may be fine.
const ASKS_EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Connection {
    reach: Reach,
    server: Option<Server>,
    live: Option<Rc<Live>>,
    presence: Presence,
    following: Option<Task<()>>,
}

/// Whether the app's window is in front. It may already have been, if that it wasn't went unsaid.
pub struct InFront(pub bool);

impl EventEmitter<InFront> for Connection {}

struct Shared(Entity<Connection>);
impl Global for Shared {}

impl Connection {
    /// The one there is. To be observed.
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(Shared(connection)) = cx.try_global() {
            return connection.clone();
        }
        let connection = cx.new(|_| Self::default());
        cx.set_global(Shared(connection.clone()));
        connection
    }

    /// While this is so, errors for want of the server needn't each say it.
    pub fn is_trouble(&self) -> bool {
        self.reach.is_trouble()
    }

    /// How whoever's logged in is connected.
    pub fn socket(&self) -> Socket {
        self.reach.socket
    }

    /// Which server it's about from now on.
    pub fn follow(&mut self, server: &Server, cx: &mut Context<Self>) {
        let mut reach = server.reach();
        self.server = Some(server.clone());
        self.reach = *reach.borrow_and_update();
        self.following = Some(cx.spawn(async move |connection, cx| {
            while reach.changed().await.is_ok() {
                let now = *reach.borrow_and_update();
                let told = connection.update(cx, |connection, cx| {
                    connection.reach = now;
                    cx.notify();
                });
                if told.is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    /// Whoever's logged in is connected with this one, or nobody is.
    pub fn set_live(&mut self, live: Option<Rc<Live>>) {
        self.live = live;
    }

    /// Where whoever's at this computer is, so far.
    pub fn presence(&self) -> &Presence {
        &self.presence
    }

    fn change_presence(&mut self, change: impl FnOnce(&mut Presence)) {
        let before = self.presence.clone();
        change(&mut self.presence);
        if self.presence != before
            && let Some(live) = &self.live
        {
            live.set_presence(self.presence.clone());
        }
    }

    /// Which chat's open, as the server knows it. `beside`: likewise a thread, next to its channel or without that.
    pub fn set_chat(&mut self, chat: Option<String>, beside: Option<String>) {
        self.change_presence(|presence| (presence.chat, presence.side_chat) = (chat, beside));
    }

    /// Whether somebody's looking: only then what's open is read (`utils/inFront.js`).
    pub fn is_in_front(&self) -> bool {
        self.presence.is_visible
    }

    /// Whether the window is.
    pub fn set_in_front(&mut self, is_in_front: bool, cx: &mut Context<Self>) {
        if is_in_front && let Some(live) = &self.live {
            live.input();
            // The computer may have been asleep, or somewhere else.
            live.check();
        }
        self.change_presence(|presence| presence.is_visible = is_in_front);
        cx.emit(InFront(is_in_front));
    }

    /// Something was pressed, or the mouse moved: somebody's there.
    pub fn input(&self) {
        if let Some(live) = &self.live {
            live.input();
        }
    }

    /// Any answer says that it's back.
    fn ask(&self, cx: &App) {
        if let Some(server) = &self.server {
            let answer = server.get("config").done();
            cx.background_executor().spawn(async move { drop(answer.await) }).detach();
        }
    }

    fn try_now(&self, cx: &App) {
        if let Some(live) = &self.live {
            live.try_now();
        }
        self.ask(cx);
    }
}

/// At the top of the page, while the server can't be reached.
pub struct Strip {
    connection: Entity<Connection>,
    is_shown: bool,
    /// What there's to wait for while there's trouble. Nothing runs otherwise.
    waiting: Option<Task<()>>,
    _changes: Subscription,
}

impl Strip {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let connection = Connection::of(cx);
        let changes = cx.observe(&connection, |strip, _, cx| strip.follow(cx));
        let mut strip = Self { connection, is_shown: false, waiting: None, _changes: changes };
        strip.follow(cx);
        strip
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        if !self.connection.read(cx).is_trouble() {
            self.waiting = None;
            self.is_shown = false;
        } else if self.waiting.is_none() {
            self.waiting = Some(cx.spawn(async move |strip, cx| {
                cx.background_executor().timer(SHOWN_AFTER).await;
                let mut asked = Instant::now();
                loop {
                    let counted = strip.update(cx, |strip, cx| {
                        strip.is_shown = true;
                        let connection = strip.connection.read(cx);
                        if connection.reach.is_silent() && asked.elapsed() >= ASKS_EVERY {
                            connection.ask(cx);
                            asked = Instant::now();
                        }
                        cx.notify();
                    });
                    if counted.is_err() {
                        return;
                    }
                    cx.background_executor().timer(COUNTS_EVERY).await;
                }
            }));
        }
        cx.notify();
    }
}

/// Until it tries again, if it's waiting to.
fn seconds(socket: Socket, now: Instant) -> Option<u64> {
    let Socket::Waiting { until } = socket else { return None };
    let left = until.saturating_duration_since(now).as_millis().div_ceil(1000);
    u64::try_from(left).ok().filter(|left| *left > 0)
}

impl Render for Strip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_shown {
            return div();
        }
        let colours = cx.colours();
        let next: SharedString =
            match seconds(self.connection.read(cx).reach.socket, Instant::now()) {
                Some(seconds) => cx.t_with("errors.connection.retryIn", &[("seconds", &seconds)]),
                None => cx.t("errors.connection.retrying"),
            };
        let pulse = Animation::new(Duration::from_millis(1400)).repeat().with_easing(|time| {
            // There and back.
            ease_in_out(1. - (time * 2. - 1.).abs())
        });
        let dot = div()
            .flex_none()
            .size(px(8.))
            .rounded_full()
            .bg(colour(colours.warning))
            .with_animation("pulse", pulse, |dot, at| dot.opacity(1. - 0.65 * at));
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .gap_x(px(4.))
            .child(div().font_weight(gpui::FontWeight::BOLD).child(cx.t("errors.connection.lost")))
            .child(div().text_color(colour(colours.fg_muted)).child(next));
        let now = Button::new("try-now", cx.t("errors.connection.tryNow"))
            .kind(Kind::Link)
            .size(Size::Bare)
            .called("try-now")
            .on_press(cx.listener(|strip, _, _, cx| strip.connection.read(cx).try_now(cx)));
        let strip = div()
            .id("connection-strip")
            .role(Role::Status)
            .aria_label(cx.t("errors.connection.lost"))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(7.))
            .px(px(14.))
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .bg(colour(colours.warning_soft))
            .text_color(colour(colours.fg))
            .text_size(px(TEXT_MD))
            .child(dot)
            .child(words)
            .child(div().flex_none().font_weight(gpui::FontWeight::MEDIUM).child(now));
        div().flex_none().named("strip").child(strip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_down_to_the_next_try() {
        let now = Instant::now();
        let waiting = |ms| Socket::Waiting { until: now + Duration::from_millis(ms) };
        assert_eq!(seconds(waiting(3000), now), Some(3));
        assert_eq!(seconds(waiting(2001), now), Some(3));
        assert_eq!(seconds(waiting(1), now), Some(1));
        assert_eq!(seconds(waiting(0), now), None);
        assert_eq!(seconds(Socket::Connecting, now), None);
    }
}
