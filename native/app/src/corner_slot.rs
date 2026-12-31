//! The corner of the page (`cornerSlot.js`, `useCornerDrag.js`): one small player at a time goes on there, whatever page is open.
//! Whoever wanted it first has it until they don't want it any more. It's dragged into any of the four.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, DispatchPhase, Div, Entity, Global, Hitbox, HitboxBehavior, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window, canvas, div, point,
    prelude::*, px,
};
use voicaw_client::settings::Corner;
use voicaw_client::theme::HEADER_HEIGHT;

use crate::look::Looks;
use crate::named::Named;
use crate::ui::{falls, placed};

/// How wide anything there is at most.
pub const WIDE: f32 = 320.;
/// Its corners.
pub const ROUND: f32 = 8.;
const MARGIN: Pixels = px(16.);
/// Moved less than this, it was pressed, not dragged.
const DRAGS: f64 = 6.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    /// Somebody's screen or camera.
    Call,
    /// From a message.
    Video,
    /// What a voice channel watches together.
    Party,
}

/// Whoever has it, and then those who wait.
#[derive(Default)]
struct Queue(Vec<Player>);

impl Queue {
    fn is_of(&self, player: Player) -> bool {
        self.0.first() == Some(&player)
    }

    fn is_free_for(&self, player: Player) -> bool {
        self.0.is_empty() || self.is_of(player)
    }

    /// Whether that's new.
    fn want(&mut self, player: Player, is_wanted: bool) -> bool {
        let is_new = self.0.contains(&player) != is_wanted;
        match is_wanted {
            true if is_new => self.0.push(player),
            true => {}
            false => self.0.retain(|one| *one != player),
        }
        is_new
    }
}

struct Dragged {
    from: Point<Pixels>,
    was_at: Bounds<Pixels>,
    /// Its top left corner by now, once it's moved.
    at: Option<Point<Pixels>>,
}

/// To be observed.
#[derive(Default)]
pub struct CornerSlot {
    queue: Queue,
    /// The page has buttons where the lower ones are.
    is_raised: bool,
    room: Rc<Cell<Bounds<Pixels>>>,
    place: Rc<Cell<Bounds<Pixels>>>,
    dragged: Option<Dragged>,
}

struct Shared(Entity<CornerSlot>);
impl Global for Shared {}

impl CornerSlot {
    /// The one there is.
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(Shared(slot)) = cx.try_global() {
            return slot.clone();
        }
        let slot = cx.new(|_| Self::default());
        cx.set_global(Shared(slot.clone()));
        slot
    }

    pub fn is_of(&self, player: Player) -> bool {
        self.queue.is_of(player)
    }

    pub fn is_free_for(&self, player: Player) -> bool {
        self.queue.is_free_for(player)
    }

    /// From now on, or not any more.
    pub fn want(&mut self, player: Player, is_wanted: bool, cx: &mut Context<Self>) {
        let had_it = self.is_of(player);
        if self.queue.want(player, is_wanted) {
            // It's gone from under the pointer.
            self.dragged.take_if(|_| had_it);
            cx.notify();
        }
    }

    /// Whatever's in a lower corner is in the upper one meanwhile.
    pub fn raise(&mut self, is_raised: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.is_raised, is_raised) != is_raised {
            cx.notify();
        }
    }

    fn corner(&self, cx: &App) -> Corner {
        match cx.settings().pip.corner {
            Corner::BottomLeft if self.is_raised => Corner::TopLeft,
            Corner::BottomRight if self.is_raised => Corner::TopRight,
            corner => corner,
        }
    }

    fn press(&mut self, event: &MouseDownEvent) {
        let (from, was_at) = (event.position, self.place.get());
        self.dragged = Some(Dragged { from, was_at, at: None });
    }

    /// Whether it's dragged.
    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.let_go(cx);
            return false;
        }
        let room = self.room.get();
        let Some(dragged) = &mut self.dragged else { return false };
        let by = event.position - dragged.from;
        if dragged.at.is_none() && by.magnitude() < DRAGS {
            return false;
        }
        let to = dragged.was_at.origin + by;
        let last =
            room.bottom_right() - point(dragged.was_at.size.width, dragged.was_at.size.height);
        dragged.at = Some(to.min(&last).max(&room.origin));
        cx.notify();
        true
    }

    /// Into the nearest corner. Whether it was dragged.
    fn let_go(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(Dragged { was_at, at: Some(at), .. }) = self.dragged.take() else { return false };
        let (middle, room) = (Bounds::new(at, was_at.size).center(), self.room.get().center());
        let corner = Corner::of(middle.x < room.x, middle.y < room.y);
        cx.change_settings(|settings| settings.pip.corner = corner);
        cx.notify();
        true
    }
}

/// It's dragged by whatever of it isn't a button. Its first child, so that this hears of the mouse before what's in it.
fn drags(slot: Entity<CornerSlot>) -> impl IntoElement {
    let listen = move |_: Bounds<Pixels>, area: Hitbox, window: &mut Window, _: &mut App| {
        let pressed = slot.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            let is_it = event.button == MouseButton::Left && area.is_hovered(window);
            if phase == DispatchPhase::Bubble && is_it {
                pressed.update(cx, |slot, _| slot.press(event));
            }
        });
        let moved = slot.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            let is_held = moved.read(cx).dragged.is_some();
            if phase == DispatchPhase::Capture
                && is_held
                && moved.update(cx, |slot, cx| slot.drag(event, cx))
            {
                cx.stop_propagation();
            }
        });
        let let_go = slot.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            // It isn't a click on what's under it then.
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && let_go.update(cx, CornerSlot::let_go)
            {
                cx.stop_propagation();
            }
        });
    };
    canvas(|bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal), listen)
        .absolute()
        .inset_0()
}

/// Over all of the window: `player`, so wide, in its corner.
pub fn show(slot: &Entity<CornerSlot>, width: f32, player: impl IntoElement, cx: &App) -> Div {
    let this = slot.read(cx);
    let top = px(HEADER_HEIGHT) + MARGIN;
    let to = this.dragged.as_ref().and_then(|it| it.at);
    let corner = div().absolute().w(px(width));
    let corner = match (to, this.corner(cx)) {
        (Some(at), _) => {
            let at = at - this.room.get().origin;
            corner.left(at.x).top(at.y).cursor_grabbing()
        }
        (None, Corner::TopLeft) => corner.top(top).left(MARGIN),
        (None, Corner::TopRight) => corner.top(top).right(MARGIN),
        (None, Corner::BottomLeft) => corner.bottom(MARGIN).left(MARGIN),
        (None, Corner::BottomRight) => corner.bottom(MARGIN).right(MARGIN),
    };
    let corner = corner
        .id("corner")
        .occlude()
        .when(to.is_none(), |it| it.cursor_grab())
        .rounded(px(ROUND))
        .shadow(vec![falls(cx.colours().popup_shadow, 2., 8.)])
        .child(placed(&this.place))
        // Naming it would take it out of its corner.
        .child(div().absolute().inset_0().child(div().size_full().named("corner")))
        .child(drags(slot.clone()))
        .child(player);
    div().absolute().inset_0().child(placed(&this.room)).child(corner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_has_it_until_it_goes() {
        let mut queue = Queue::default();
        assert!(queue.is_free_for(Player::Video) && !queue.is_of(Player::Video));
        assert!(queue.want(Player::Video, true));
        assert!(queue.want(Player::Call, true));
        assert!(!queue.want(Player::Video, true));
        assert!(queue.is_of(Player::Video) && !queue.is_free_for(Player::Call));
        assert!(queue.want(Player::Video, false));
        assert!(queue.is_of(Player::Call) && !queue.is_free_for(Player::Video));
        assert!(queue.want(Player::Call, false) && !queue.want(Player::Call, false));
        assert!(queue.is_free_for(Player::Video));
    }
}
