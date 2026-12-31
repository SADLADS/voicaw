//! What's pinned in a chat, the last first, under the button in its header (`PinnedMessages.jsx`).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, Render, ScrollHandle, SharedString,
    Subscription, Task, Window, div, prelude::*, px,
};
use voicaw_client::problem::Problem;

use super::around::Between;
use super::panel::{
    Alone, Place, alone, failed, head, jump, message, note, nothing, on_escape, panel, small, title,
};
use crate::assets::icon;
use crate::header_button::{Is, Under, header_button};
use crate::known::Known;
use crate::look::Looks;
use crate::messages::{MessageAlone, OpenChat, Told};
use crate::named::Named;
use crate::ui::{colour, icon, placed};

pub struct Pins {
    messages: Entity<OpenChat>,
    known: Rc<Between>,
    open: Option<Open>,
    /// Where the button is, and what's under it.
    button: Place,
    at: Place,
}

struct Open {
    /// None until they've come.
    pins: Option<Vec<Alone>>,
    trouble: Option<SharedString>,
    scroll: ScrollHandle,
    loading: Task<()>,
    _escape: Subscription,
}

/// What's pressed in one of them.
impl EventEmitter<Told> for Pins {}

impl Pins {
    pub fn new(messages: Entity<OpenChat>, known: Rc<Between>, cx: &mut Context<Self>) -> Self {
        cx.subscribe(&messages, |this, _, told: &Told, cx| {
            if let Told::PinsChanged = told {
                this.load(cx);
            }
        })
        .detach();
        Self { messages, known, open: None, button: Place::default(), at: Place::default() }
    }

    pub fn show(&mut self, cx: &mut Context<Self>) {
        let (loading, scroll) = (Task::ready(()), ScrollHandle::new());
        let escape = on_escape(|this: &mut Self, _, cx| this.close(cx), cx);
        self.open = Some(Open { pins: None, trouble: None, scroll, loading, _escape: escape });
        self.load(cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open.take().is_some() {
            cx.notify();
        }
    }

    /// Somebody's called something else, or looks different.
    pub fn faces_changed(&mut self, cx: &mut Context<Self>) {
        for (_, said) in self.open.iter().flat_map(|open| open.pins.iter().flatten()) {
            said.update(cx, MessageAlone::faces_changed);
        }
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let chat = self.messages.read(cx).chat().clone();
        let Some(open) = &mut self.open else { return };
        open.loading = cx.spawn(async move |this, cx| {
            let pins = chat.pins().await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                let pins = pins.map(|pins| {
                    pins.into_iter().map(|one| alone(Arc::new(one), &this.known, cx)).collect()
                });
                let Some(open) = &mut this.open else { return };
                match pins {
                    Ok(pins) => (open.pins, open.trouble) = (Some(pins), None),
                    Err(why) => {
                        open.trouble = Some(Problem::chat(&why, cx.language()).text.into());
                    }
                }
                cx.notify();
            });
        });
    }

    /// It's gone from the list at once.
    fn unpin(&mut self, message: i64, cx: &mut Context<Self>) {
        let Some(pins) = self.open.as_mut().and_then(|open| open.pins.as_mut()) else { return };
        pins.retain(|(one, _)| one.id.stored() != Some(message));
        cx.notify();
        let done = self.messages.update(cx, |chat, cx| chat.set_pinned(message, false, cx));
        cx.spawn(async move |this, cx| {
            let Err(why) = done.await else { return };
            let _ = this.update(cx, |this, cx| {
                if let Some(open) = &mut this.open {
                    open.trouble = Some(Problem::chat(&why, cx.language()).text.into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn list(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = &self.open else { return Vec::new() };
        // Only what this device kept is shown: nothing can be done.
        let can_pin = !self.messages.read(cx).is_kept() && self.known.may().pin;
        let mut inside = Vec::new();
        if let Some(why) = &open.trouble {
            inside.push(failed(why, cx).into_any_element());
        }
        let Some(pins) = &open.pins else {
            if open.trouble.is_none() {
                inside.push(note(cx.t("common.loading"), cx).into_any_element());
            }
            return inside;
        };
        if pins.is_empty() {
            let how = if can_pin { "chat.pins.emptyCanPin" } else { "chat.pins.emptyHint" };
            let empty = nothing("no-pins", cx.t("chat.pins.empty"), cx.t(how), cx);
            inside.push(empty.into_any_element());
        }
        for (one, said) in pins {
            let Some(id) = one.id.stored() else { continue };
            let to = cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.messages.update(cx, |chat, cx| chat.find(id, cx));
            });
            let unpin = cx.listener(move |this, _: &ClickEvent, _, cx| this.unpin(id, cx));
            // Each has its own of what's drawn in it.
            let actions = window.with_id(("pin", id as u64), |window| {
                let unpin =
                    can_pin.then(|| small("unpin", cx.t("common.unpin"), unpin, window, cx));
                let to = jump(to, window, cx).named_as(|| format!("jump {id}"));
                let unpin = unpin.map(|it| it.named_as(|| format!("unpin {id}")));
                div().flex().items_center().gap(px(4.)).child(to).children(unpin)
            });
            inside.push(message(one, said, (None, actions), &self.known, cx).into_any_element());
        }
        inside
    }
}

impl Render for Pins {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_channel = self.known.of.is_in_guild();
        let label = if is_channel { "guilds.view.pinnedMessages" } else { "chat.pins.title" };
        let label = cx.t(label);
        let shade = colour(cx.colours().fg);
        let under = if is_channel { Under::Channel(None) } else { Under::Chat(shade) };
        let toggle = cx.listener(
            |this, _: &ClickEvent, _, cx| {
                if this.open.is_some() { this.close(cx) } else { this.show(cx) }
            },
        );
        let sign = ("pins", icon::THUMBTACK);
        let is = if self.open.is_some() { Is::On } else { Is::Off };
        let button =
            header_button(sign, (label.clone(), label.clone()), is, under, toggle, window, cx);
        let scroll = self.open.as_ref().map(|open| open.scroll.clone());
        let open = scroll.map(|scroll| {
            let inside = self.list(window, cx);
            let close = cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx));
            let close = small("close-pins", cx.t("common.close"), close, window, cx);
            let wide = icon::wide(icon::THUMBTACK);
            let sign = icon(icon::THUMBTACK).size(px(16. * wide)).text_color(shade);
            // As wide as every icon's box.
            let sign = div().flex_none().w(px(20.)).flex().justify_center().child(sign);
            let head = head(cx)
                .child(sign)
                .child(title(cx.t("chat.pins.heading")))
                .child(close.named("close-pins"));
            let this = cx.weak_entity();
            let close = Rc::new(move |_: &mut Window, cx: &mut gpui::App| {
                let _ = this.update(cx, |this, cx| this.close(cx));
            });
            let (at, parts) = ((&self.at, &self.button), (head.into_any_element(), inside));
            panel(("pins-panel", label), at, parts, &scroll, close, window, cx)
        });
        div().relative().child(button).child(placed(&self.button)).children(open)
    }
}
