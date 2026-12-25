//! Which server somebody logs in to, and another (`ServerChoice.jsx`).

use gpui::{
    Context, Entity, Focusable, Render, SharedString, Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::editor::Field;
use voicaw_client::server::{NotFound, Place};

use crate::button::{Button, Kind};
use crate::form;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::session::Sessions;
use crate::ui::{colour, text};

use super::super::{hint, other_way, wrong};

pub struct ServerChoice {
    sessions: Entity<Sessions>,
    address: Entity<MessageBox>,
    is_open: bool,
    looking: Option<Task<()>>,
    trouble: Option<SharedString>,
}

impl ServerChoice {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let label = cx.t("auth.server.addressPlaceholder");
        let address = form::field(Field::Line, label, None, window, cx);
        cx.subscribe(&address, |this, _, event, cx| {
            if matches!(event, BoxEvent::Submitted) {
                this.connect(cx);
            }
        })
        .detach();
        let sessions = Sessions::of(cx);
        Self { sessions, address, is_open: false, looking: None, trouble: None }
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        let typed = self.address.read(cx).editor().text().to_owned();
        if self.looking.is_some() {
            return;
        }
        self.trouble = None;
        self.looking = Some(cx.spawn(async move |this, cx| {
            let looking = async move { Place::find(&typed).await };
            let found = cx.background_spawn(looking).await;
            let _ = this.update(cx, |this, cx| {
                this.looking = None;
                match found {
                    Ok(place) => this.go_to(place, cx),
                    Err(why) => {
                        this.trouble = Some(match why {
                            NotFound::NoAddress => cx.t("auth.server.invalidAddress"),
                            NotFound::NotEncrypted => cx.t("auth.server.insecure"),
                            NotFound::Unreachable => cx.t("auth.server.unreachable"),
                        });
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The login page is a new one for another server.
    fn go_to(&mut self, place: Place, cx: &mut Context<Self>) {
        self.is_open = false;
        if self.now(cx).as_ref() != Some(&place) {
            self.sessions.update(cx, |sessions, cx| sessions.choose(place, cx));
        }
    }

    fn now(&self, cx: &Context<Self>) -> Option<Place> {
        self.sessions.read(cx).server().map(|server| server.place().clone())
    }
}

impl Render for ServerChoice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(now) = self.now(cx) else { return div() };
        if !self.is_open {
            let words = cx.t_with("auth.server.current", &[("host", &now.name())]);
            let change = other_way("change-server", cx.t("auth.server.change")).on_press(
                cx.listener(|this, _, window, cx| {
                    this.is_open = true;
                    window.focus(&this.address.focus_handle(cx), cx);
                    cx.notify();
                }),
            );
            return div()
                .mt(px(-8.))
                .mb(px(16.))
                .flex()
                .flex_wrap()
                .justify_center()
                .text_size(px(13.))
                .line_height(relative(1.5))
                .text_color(colour(cx.colours().fg_muted))
                .child(div().min_w_0().child(text(format!("{words} ·\u{a0}"))))
                .child(change);
        }
        let is_busy = self.looking.is_some();
        let label = if is_busy { cx.t("auth.pleaseWait") } else { cx.t("auth.server.connect") };
        let connect = Button::new("connect", label)
            .tall()
            .called("connect")
            .disabled(is_busy)
            .on_press(cx.listener(|this, _, _, cx| this.connect(cx)));
        let ours = (!now.is_ours()).then(|| {
            let host = Place::ours().name();
            Button::new("ours", cx.t_with("auth.server.useBuiltIn", &[("host", &host)]))
                .kind(Kind::Secondary)
                .tall()
                .called("ours")
                .disabled(is_busy)
                .on_press(cx.listener(|this, _, _, cx| this.go_to(Place::ours(), cx)))
        });
        let cancel = other_way("cancel", cx.t("auth.server.cancel")).disabled(is_busy).on_press(
            cx.listener(|this, _, _, cx| {
                this.is_open = false;
                this.trouble = None;
                cx.notify();
            }),
        );
        let ways = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(connect)
            .children(ours)
            .child(cancel);
        div()
            .mb(px(16.))
            .child(hint(cx.t("auth.server.hint"), cx))
            .children(self.trouble.clone().map(|trouble| wrong(trouble, cx)))
            .child(form::framed(&self.address, window, cx).mb(px(8.)).named("address"))
            .child(ways)
    }
}
