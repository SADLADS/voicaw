//! What's large in a call while its chat isn't open: in the corner of whatever page is (`StreamCorner.jsx`); or in a window of
//! its own, whichever page is open (`StreamPopout.jsx`).

use gpui::{AnyWindowHandle, App, Context, Entity, Render, Window, div, prelude::*, px};

use super::Calling;
use super::stage::{Spot, StageView};
use crate::corner_slot::{self, CornerSlot, Player, WIDE};
use crate::full::Leave;
use crate::home::Home;
use crate::look::Looks;
use crate::own_window;

pub struct Elsewhere {
    home: Entity<Home>,
    calling: Entity<Calling>,
    slot: Entity<CornerSlot>,
    corner: Option<Entity<StageView>>,
    window: Option<AnyWindowHandle>,
    is_opening: bool,
}

impl Elsewhere {
    pub fn new(home: Entity<Home>, calling: Entity<Calling>, cx: &mut Context<Self>) -> Self {
        let slot = CornerSlot::of(cx);
        cx.observe(&calling, |this, _, cx| this.changed(cx)).detach();
        cx.observe(&slot, |_, _, cx| cx.notify()).detach();
        cx.on_release(|this, cx| {
            this.slot.update(cx, |slot, cx| {
                slot.want(Player::Call, false, cx);
                slot.raise(false, cx);
            });
            this.close_window(cx);
        })
        .detach();
        let mut this = Self { home, calling, slot, corner: None, window: None, is_opening: false };
        this.changed(cx);
        this
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let calling = self.calling.read(cx);
        let is_in_window = calling.is_in_window();
        let is_here = calling.looking().stage().is_some() && !is_in_window;
        let is_on_page = calling.is_on_page();
        let is_ours = calling.is_ours_large();
        self.slot.update(cx, |slot, cx| {
            // The page's own bar is where the lower corners are.
            slot.raise(is_here && is_on_page, cx);
            slot.want(Player::Call, is_here && !is_on_page && !is_ours, cx);
        });
        if !is_in_window {
            self.close_window(cx);
        } else if self.window.is_none() && !self.is_opening {
            self.open_window(cx);
        }
        cx.notify();
    }

    fn open_window(&mut self, cx: &mut Context<Self>) {
        self.is_opening = true;
        let (home, calling) = (self.home.clone(), self.calling.clone());
        let make = move |window: &mut Window, cx: &mut App| {
            cx.new(|cx| StageView::new(home, calling, Spot::Window, window, cx))
        };
        let opened = own_window::open(cx.t("voice.stream.defaultWindowTitle"), make, cx);
        cx.spawn(async move |this, cx| {
            let window = opened.await;
            let is_kept = this.update(cx, |this, cx| {
                this.is_opening = false;
                // It may have been brought back, or be over, before it was there.
                let is_wanted = this.calling.read(cx).is_in_window();
                match &window {
                    Ok(window) if is_wanted => this.window = Some(*window),
                    Ok(_) => {}
                    Err(_) => this.calling.update(cx, |it, cx| it.set_in_window(false, cx)),
                }
                is_wanted
            });
            if let Ok(window) = window
                && !is_kept.unwrap_or(false)
            {
                cx.update(|cx| own_window::close(window, cx));
            }
        })
        .detach();
    }

    fn close_window(&mut self, cx: &mut App) {
        if let Some(window) = self.window.take() {
            own_window::close(window, cx);
        }
    }

    /// Whether it has the corner is known by now.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_there = self.slot.read(cx).is_of(Player::Call);
        if !is_there {
            if let Some(stage) = self.corner.take().filter(|it| it.read(cx).is_full()) {
                stage.update(cx, |_, cx| cx.emit(Leave));
            }
        } else if self.corner.is_none() {
            let (home, calling) = (self.home.clone(), self.calling.clone());
            let stage = cx.new(|cx| StageView::new(home, calling, Spot::Corner, window, cx));
            cx.observe(&stage, |_, _, cx| cx.notify()).detach();
            self.corner = Some(stage);
        }
    }
}

impl Render for Elsewhere {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(window, cx);
        let Some(stage) = self.corner.clone().filter(|it| !it.read(cx).is_full()) else {
            return div();
        };
        let stage = div().w_full().h(px(WIDE * 9. / 16.)).child(stage);
        corner_slot::show(&self.slot, WIDE, stage, cx)
    }
}
