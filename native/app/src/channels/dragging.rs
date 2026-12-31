//! Dragging channels, and categories with theirs, to another place in the list (`hooks/useChannelDrag.js`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DispatchPhase, Div, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Stateful, Window, canvas, div, point, prelude::*,
    px,
};
use voicaw_client::guilds::{Beside, Block, Goes, Moving, category_goes, channel_goes};

use super::{Channels, Section};
use crate::look::Looks;
use crate::ui::{colour, falls};

/// How far the pointer has to go before it's not a click.
pub(super) const MOVES: f64 = 5.;
/// So near the list's top or bottom it scrolls, so far with every move.
const EDGE: Pixels = px(32.);
const SCROLLS: Pixels = px(12.);

/// What the list leaves free beside its lines, over the first and under the last.
pub(super) const SIDE: Pixels = px(8.);
pub(super) const OVER: Pixels = px(8.);
pub(super) const UNDER: Pixels = px(16.);

pub(super) type Place = Rc<Cell<Bounds<Pixels>>>;

struct Held {
    what: Moving,
    from: Point<Pixels>,
    now: Point<Pixels>,
    /// How far down it was taken, and how high it is.
    taken_at: Pixels,
    height: Pixels,
    /// Once it's gone far enough.
    goes: Option<Goes>,
}

/// What's dragged, and where all of them are.
#[derive(Default)]
pub(super) struct Dragging {
    held: Option<Held>,
    /// A channel's line, or a category with its channels.
    places: RefCell<HashMap<Moving, Place>>,
    /// Only the categories' own lines.
    heads: RefCell<HashMap<i64, Place>>,
}

impl Dragging {
    pub fn place(&self, of: Moving) -> Place {
        self.places.borrow_mut().entry(of).or_default().clone()
    }

    pub fn head(&self, category: i64) -> Place {
        self.heads.borrow_mut().entry(category).or_default().clone()
    }

    fn dragged(&self) -> Option<(&Held, Goes)> {
        let held = self.held.as_ref()?;
        Some((held, held.goes?))
    }

    pub fn is_dragged(&self, what: Moving) -> bool {
        self.dragged().is_some_and(|(held, _)| held.what == what)
    }

    /// As high as what was taken from there.
    pub fn gap(&self) -> Div {
        div().h(self.held.as_ref().map_or(px(0.), |held| held.height))
    }

    /// Where it would go, for a pointer at `y`.
    fn goes(&self, what: Moving, sections: &[Section], y: f32) -> Goes {
        let ends = |place: &Place| (place.get().top().into(), place.get().bottom().into());
        let categories = sections.iter().filter_map(|section| section.category.as_ref());
        if let Moving::Category(dragged) = what {
            let blocks = categories.filter(|category| category.id != dragged).map(|category| {
                let (top, bottom) = ends(&self.place(Moving::Category(category.id)));
                let (head_top, head_bottom) = ends(&self.head(category.id));
                Block { id: category.id, top, bottom, middle: f32::midpoint(head_top, head_bottom) }
            });
            return category_goes(&blocks.collect::<Vec<_>>(), y);
        }
        let mut rows = Vec::new();
        for section in sections {
            let category = section.category.as_ref().map(|category| category.id);
            rows.extend(category.map(|id| {
                let (top, bottom) = ends(&self.head(id));
                Beside { what: Moving::Category(id), category: None, top, bottom }
            }));
            let channels = section.rows.iter().map(|row| Moving::Channel(row.channel.id));
            rows.extend(channels.filter(|channel| *channel != what).map(|what| {
                let (top, bottom) = ends(&self.place(what));
                Beside { what, category, top, bottom }
            }));
        }
        channel_goes(&rows, y)
    }
}

impl Channels {
    /// Where the first of the list would be if it weren't scrolled.
    fn top(&self) -> Pixels {
        self.scroll.bounds().top() + self.scroll.offset().y
    }

    /// It may be to drag it.
    pub(super) fn press(
        what: Moving,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, press: &MouseDownEvent, _, _| {
            let was = this.dragging.place(what).get();
            this.dragging.held = Some(Held {
                what,
                from: press.position,
                now: press.position,
                taken_at: press.position.y - was.top(),
                height: was.size.height,
                goes: None,
            });
        })
    }

    /// For a pointer at `y` that has something. Says by how much.
    pub(super) fn scroll_at_edge(&self, y: Pixels) -> Pixels {
        let (list, was) = (self.scroll.bounds(), self.scroll.offset());
        let by = if y < list.top() + EDGE {
            SCROLLS
        } else if y > list.bottom() - EDGE {
            -SCROLLS
        } else {
            px(0.)
        };
        let to = (was.y + by).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(point(was.x, to));
        to - was.y
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(held) = &self.dragging.held else { return };
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging.held = None;
            return cx.notify();
        }
        let (what, y) = (held.what, event.position.y);
        if held.goes.is_none() && (event.position - held.from).magnitude() < MOVES {
            return;
        }
        let scrolled = self.scroll_at_edge(y);
        let Some((_, Some(sections))) = self.open(cx) else { return };
        // They're still where they were drawn last.
        let mut goes = self.dragging.goes(what, &sections, (y - scrolled).into());
        goes.line += f32::from(scrolled - self.top());
        if let Some(held) = &mut self.dragging.held {
            (held.now, held.goes) = (event.position, Some(goes));
        }
        cx.notify();
    }

    /// Whether something was dragged.
    fn let_go(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(Held { what, goes: Some(goes), .. }) = self.dragging.held.take() else {
            return false;
        };
        if let Some((guild, _)) = self.open(cx) {
            self.home.update(cx, |home, cx| home.move_there(guild.id, what, goes, cx));
        }
        cx.notify();
        true
    }

    /// Hears where the pointer goes, outside the list too.
    pub(super) fn follow(cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let listen = move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let moved = this.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                if moved.read(cx).dragging.held.is_some() {
                    moved.update(cx, |this, cx| this.drag(event, cx));
                } else if moved.read(cx).carrying.is_held() {
                    moved.update(cx, |this, cx| this.carry(event, cx));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture
                    && event.button == MouseButton::Left
                    && this.update(cx, |this, cx| this.let_go(cx) || this.put_down(cx))
                {
                    // It's no click on what it was let go over.
                    cx.stop_propagation();
                }
            });
        };
        canvas(|_, _, _| {}, listen).absolute()
    }

    /// `what`'s dragged: under the pointer, over all the others, with a line where it would go.
    pub(super) fn over_others(&self, what: AnyElement, cx: &App) -> Option<Div> {
        let (held, goes) = self.dragging.dragged()?;
        let top = held.now.y - held.taken_at - self.top() - OVER;
        let what = div().absolute().left_0().right_0().top(top).child(what);
        let line = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(goes.line - 1.) - OVER)
            .h(px(2.))
            .rounded(px(1.))
            .bg(colour(cx.side_colours().online));
        // Nothing shows that the pointer's over it meanwhile.
        let cover = Self::hand().block_mouse_except_scroll();
        Some(self.over_all().child(what).child(line).child(cover))
    }

    /// Exactly over all the lines: the list would be longer for anything past them, but not for what's in here.
    fn over_all(&self) -> Div {
        let all = self.scroll.bounds().size.height + self.scroll.max_offset().y;
        div().absolute().left(SIDE).right(SIDE).top(OVER).h(all - OVER - UNDER)
    }

    /// The pointer holds something wherever it goes there.
    fn hand() -> Div {
        div().absolute().inset_0().cursor(CursorStyle::ClosedHand)
    }

    /// While somebody's carried: what's under the pointer lights up all the same.
    pub(super) fn covered(&self) -> Option<Div> {
        self.carrying.is_on().then(|| self.over_all().child(Self::hand()))
    }
}

/// How a line or a category looks that's dragged.
pub(super) fn lifted(what: Stateful<Div>, is_open: bool, cx: &App) -> AnyElement {
    let colours = cx.side_colours();
    what.my(px(0.))
        .rounded(px(4.))
        .when(!is_open, |it| it.bg(colour(colours.bg_elevated_hover)))
        .shadow(vec![falls(colours.shadow, 4., 12.)])
        .into_any_element()
}
