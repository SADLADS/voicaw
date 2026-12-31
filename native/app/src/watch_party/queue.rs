//! What comes next, which can be dragged into another order (`hooks/useDragReorder.js`) and taken out.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DispatchPhase, Div, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Role, Window, canvas, deferred,
    div, prelude::*, px,
};
use voicaw_client::permissions::Permissions;
use voicaw_client::watch_party::{Item, clock, move_before, remove};

use super::panel::title;
use super::player::tool;
use super::side::{Side, added_by, label, note};
use crate::assets::icon;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, icon, lifted, placed, text};

/// How far the pointer has to go before it's dragging.
const MOVES: f64 = 5.;

struct Held {
    item: i64,
    from: Point<Pixels>,
    now: Point<Pixels>,
    /// How many of the others it would come after, once it's gone far enough.
    lands: Option<usize>,
}

/// What's dragged, and where all of them are.
#[derive(Default)]
pub(super) struct Dragged {
    held: Option<Held>,
    rows: RefCell<HashMap<i64, Rc<Cell<Bounds<Pixels>>>>>,
}

impl Side {
    /// What's dragged may be gone, or on by now.
    pub(super) fn settle(&mut self, cx: &App) {
        let queue = self.party(cx).map_or(&[][..], |party| &party.queue);
        let is_there = |id: i64| queue.iter().any(|item| item.id == id);
        self.dragged.held.take_if(|held| !is_there(held.item));
        self.dragged.rows.borrow_mut().retain(|id, _| is_there(*id));
    }

    fn queued(&self, cx: &App) -> Vec<i64> {
        let party = self.party(cx);
        party.map_or_else(Vec::new, |party| party.queue.iter().map(|item| item.id).collect())
    }

    fn press(&mut self, item: i64, at: Point<Pixels>, cx: &App) {
        let can = self.queued(cx).len() > 1;
        self.dragged.held = can.then_some(Held { item, from: at, now: at, lands: None });
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(held) = &self.dragged.held else { return };
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragged.held = None;
            return cx.notify();
        }
        let at = event.position;
        if held.lands.is_none() && (at - held.from).magnitude() < MOVES {
            return;
        }
        let rows = self.dragged.rows.borrow();
        let is_above = |id: &i64| rows.get(id).is_some_and(|row| at.y > row.get().center().y);
        let others = self.queued(cx).into_iter().filter(|id| *id != held.item);
        let lands = others.filter(is_above).count();
        drop(rows);
        if let Some(held) = &mut self.dragged.held {
            (held.now, held.lands) = (at, Some(lands));
        }
        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        let Some(Held { item, lands, .. }) = self.dragged.held.take() else { return };
        cx.notify();
        let Some(lands) = lands else { return };
        let queue = self.queued(cx);
        if queue.iter().position(|id| *id == item) == Some(lands) {
            return;
        }
        let before = queue.into_iter().filter(|id| *id != item).nth(lands);
        self.trouble = None;
        let place = self.place;
        let done = self.watch.update(cx, |watch, cx| {
            watch.change(place, cx, async move |server| {
                move_before(&server, place, item, before).await
            })
        });
        cx.spawn(async move |this, cx| {
            if let Err(failure) = done.await {
                let _ = this.update(cx, |this, cx| this.failed(&failure, cx));
            }
        })
        .detach();
    }

    fn take_out(&mut self, item: i64, cx: &mut Context<Self>) {
        self.trouble = None;
        let place = self.place;
        let done = self.watch.update(cx, |watch, cx| {
            watch.change(place, cx, async move |server| remove(&server, place, item).await)
        });
        cx.spawn(async move |this, cx| {
            if let Err(failure) = done.await {
                let _ = this.update(cx, |this, cx| this.failed(&failure, cx));
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn queue(&self, queue: &[Item], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let words = cx.t_count("voice.watchParty.upNext", queue.len() as u64, &[]);
        let head = div().flex_none().flex().flex_col().gap(px(8.)).child(label(words, cx));
        if queue.is_empty() {
            return head.child(note(cx.t("voice.watchParty.queueEmpty"), cx));
        }
        let rows: Vec<_> = queue
            .iter()
            .enumerate()
            .map(|(at, item)| self.queued_row(at, item, window, cx))
            .collect();
        let list = div().named("party-queue").relative().flex().flex_col().gap(px(4.));
        head.child(list.children(rows).child(Self::follow(cx)))
    }

    fn queued_row(
        &self,
        at: usize,
        item: &Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, may) = (item.id, self.may(cx));
        let may_move = may.has(Permissions::MANAGE_QUEUE);
        let is_mine = item.added_by == Some(self.home.read(cx).directory().me());
        let may_remove = may_move || may.has(Permissions::QUEUE_VIDEOS) && is_mine;
        let held = self.dragged.held.as_ref().filter(|held| held.lands.is_some());
        let down = held.filter(|held| held.item == id).map(|held| held.now.y - held.from.y);
        let is_here = down.is_none() && held.is_some_and(|held| held.lands == Some(at));
        let place = self.dragged.rows.borrow_mut().entry(id).or_default().clone();

        let colours = cx.colours();
        let (front, muted) = (colour(colours.fg), colour(colours.fg_muted));
        let shadow = lifted(colours);
        let line = div().absolute().top_0().left_0().right_0().h(px(2.));
        let line = is_here.then(|| line.rounded(px(6.)).bg(colour(colours.accent)));
        let title = title(item.title.as_ref(), cx);
        let grip = may_move.then(|| {
            let wide = 16. * icon::wide(icon::GRIP_VERTICAL);
            let grip = icon(icon::GRIP_VERTICAL).w(px(wide)).h(px(16.)).text_color(muted);
            div().flex_none().w(px(14.)).flex().justify_center().child(grip)
        });
        let remove = may_remove.then(|| {
            let says = cx.t("voice.watchParty.remove");
            let press = cx.listener(move |this, _: &ClickEvent, _, cx| this.take_out(id, cx));
            // Not to drag it.
            let button = tool(("party-remove", icon::XMARK, front), says, None, window, cx)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            div().id(("remove", id.unsigned_abs())).child(button.on_click(press))
        });
        // Who made one of YouTube's isn't said here, as today.
        let of = item.media.as_ref().and_then(|media| media.about(cx.language()));
        let about = [of, item.duration.map(clock), added_by(item, &self.home, cx)];
        let about: Vec<_> = about.into_iter().flatten().collect();
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(text(title.clone())))
            .child(
                div()
                    .truncate()
                    .text_size(px(12.8))
                    .text_color(muted)
                    .child(text(about.join(" · "))),
            );
        let row = div()
            .id(("queued", id.unsigned_abs()))
            .named_as(|| format!("queued {title}"))
            .role(Role::ListItem)
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(6.))
            .bg(colour(colours.bg_elevated))
            .when(may_move, |it| {
                it.cursor_grab().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.press(id, event.position, cx);
                    }),
                )
            })
            .child(placed(&place))
            .children(grip)
            .child(words)
            .children(remove)
            .children(line);
        match down {
            None => row.into_any_element(),
            // Over all the others.
            Some(down) => deferred(row.top(down).shadow(shadow).opacity(0.9)).into_any_element(),
        }
    }

    /// Hears where the pointer goes, outside the list too.
    fn follow(cx: &Context<Self>) -> impl IntoElement + use<> {
        let side = cx.entity();
        let listen = move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let moved = side.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && moved.read(cx).dragged.held.is_some() {
                    moved.update(cx, |side, cx| side.drag(event, cx));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    side.update(cx, |side, cx| side.let_go(cx));
                }
            });
        };
        canvas(|_, _, _| {}, listen).absolute()
    }
}
