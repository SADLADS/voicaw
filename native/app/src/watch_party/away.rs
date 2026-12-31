//! Where the party's player is while its channel isn't on the page: small in the corner, or in a window of its own whichever page
//! is open (`WatchPartyPlayer.jsx`, `watchPartyWindow.js`). It's the same player everywhere, so it goes on meanwhile.

use gpui::{AnyWindowHandle, App, Context, Entity, Render, Window, div, prelude::*};

use super::{Spot, WatchParty};
use crate::calling::Calling;
use crate::corner_slot::{self, CornerSlot, WIDE};
use crate::own_window;

/// Always there while somebody's logged in, so it's also what has the player made.
pub struct Away {
    watch: Entity<WatchParty>,
    slot: Entity<CornerSlot>,
    window: Option<AnyWindowHandle>,
    is_opening: bool,
}

impl Away {
    pub fn new(
        watch: Entity<WatchParty>,
        calling: &Entity<Calling>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let slot = CornerSlot::of(cx);
        cx.observe_in(&watch, window, |this, _, window, cx| this.changed(window, cx)).detach();
        cx.observe_in(calling, window, |this, _, window, cx| this.changed(window, cx)).detach();
        cx.observe(&slot, |_, _, cx| cx.notify()).detach();
        cx.on_release(|this, cx| {
            this.slot.update(cx, |slot, cx| slot.want(corner_slot::Player::Party, false, cx));
            this.close_window(cx);
        })
        .detach();
        let mut this = Self { watch, slot, window: None, is_opening: false };
        this.changed(window, cx);
        this
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        WatchParty::play(&self.watch, window, cx);
        let watch = self.watch.read(cx);
        let spot = watch.player().map(|_| watch.spot());
        self.slot.update(cx, |slot, cx| {
            slot.want(corner_slot::Player::Party, spot == Some(Spot::Corner), cx);
        });
        if spot != Some(Spot::Window) {
            self.close_window(cx);
        } else if self.window.is_none() && !self.is_opening {
            self.open_window(cx);
        }
        cx.notify();
    }

    fn open_window(&mut self, cx: &mut Context<Self>) {
        let Some(player) = self.watch.read(cx).player().cloned() else { return };
        self.is_opening = true;
        let title = own_window::OwnWindow::title(player.read(cx), cx);
        let opened = own_window::open(title, |_, _| player, cx);
        cx.spawn(async move |this, cx| {
            let window = opened.await;
            let is_kept = this.update(cx, |this, cx| {
                this.is_opening = false;
                // It may have been brought back, or be over, before it was there.
                let watch = this.watch.read(cx);
                let is_wanted = watch.player().is_some() && watch.spot() == Spot::Window;
                match &window {
                    Ok(window) if is_wanted => this.window = Some(*window),
                    Ok(_) => {}
                    Err(_) => this.watch.update(cx, |watch, cx| watch.set_in_window(false, cx)),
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
}

impl Render for Away {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let watch = self.watch.read(cx);
        let is_there =
            watch.spot() == Spot::Corner && self.slot.read(cx).is_of(corner_slot::Player::Party);
        let player = watch.player().filter(|player| is_there && !player.read(cx).is_full());
        match player.cloned() {
            Some(player) => corner_slot::show(&self.slot, WIDE, player, cx),
            None => div(),
        }
    }
}
