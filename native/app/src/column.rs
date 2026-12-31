//! Things of any height under each other, of which only those that are seen are drawn: a chat's messages.
//!
//! Where it's scrolled to is kept as a place in one of them, so nothing moves on screen when others come above it or
//! turn out higher than was thought. The heights of those that aren't seen are found a few at a time, when a frame
//! has time left. At its end it stays at its end, and if it's shorter than its room it stands at the bottom.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Style, StyleRefinement, Styled, Window, point, px,
    relative, size,
};

use crate::scroll::{Reach, Scrolled};

/// What a frame may take for those that aren't seen.
const SPARE: Duration = Duration::from_millis(2);
/// Until any was measured.
const FIRST_GUESS: Pixels = px(48.);
/// This near its end, besides the room under it, is at its end.
const NEARLY: Pixels = px(4.);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Item {
    /// As it was last time, or a guess.
    height: Option<Pixels>,
    /// It's that high now.
    is_known: bool,
}

/// The place at the top of what's seen: so far down in that one. (More than its height in the last one: the room under
/// it. Less than nothing in the first: the room above it.)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Top {
    item: usize,
    down: Pixels,
}

#[derive(Default)]
struct State {
    items: Vec<Item>,
    top: Top,
    /// It's at its end, and stays there whatever comes.
    follows: bool,
    /// It mustn't stay there: more's to come after what's here.
    goes_on: bool,
    /// Something's different since it was last placed, so if it follows, it goes to its end.
    is_changed: bool,
    width: Pixels,
    seen: Pixels,
    room: (Pixels, Pixels),
    /// Of the known ones, for a guess at the others.
    known: (Pixels, usize),
    /// This one's to be in the middle of what's seen.
    wanted: Option<usize>,
    drawn: Range<usize>,
}

impl State {
    fn guess(&self) -> Pixels {
        if self.known.1 == 0 { FIRST_GUESS } else { self.known.0 / self.known.1 as f32 }
    }

    fn height(&self, item: usize) -> Pixels {
        self.items[item].height.unwrap_or_else(|| self.guess())
    }

    fn heights(&self, items: Range<usize>) -> Pixels {
        let guess = self.guess();
        let heights = self.items[items].iter().map(|item| item.height.unwrap_or(guess));
        heights.fold(px(0.), |all, height| all + height)
    }

    fn whole(&self) -> Pixels {
        self.heights(0..self.items.len()) + self.room.0 + self.room.1
    }

    fn reach(&self) -> Reach {
        let furthest = (self.whole() - self.seen).max(px(0.));
        let above = self.heights(0..self.top.item.min(self.items.len()));
        let at = (self.room.0 + above + self.top.down).clamp(px(0.), furthest);
        Reach { at, furthest, seen: self.seen }
    }

    fn forget(&mut self, item: Item) {
        if let (Some(height), true) = (item.height, item.is_known) {
            self.known = (self.known.0 - height, self.known.1 - 1);
        }
    }

    fn measured(&mut self, item: usize, height: Pixels) {
        let before = self.items[item];
        self.forget(before);
        let guessed = before.height.is_none().then(|| self.guess());
        self.items[item] = Item { height: Some(height), is_known: true };
        self.known = (self.known.0 + height, self.known.1 + 1);
        if item == self.top.item && item + 1 < self.items.len() {
            // It was come to from below: that end of it stays where it is.
            if let Some(guessed) = guessed.filter(|_| self.top.down > px(0.)) {
                self.top.down = (self.top.down + height - guessed).max(px(0.));
            }
            self.top.down = self.top.down.min(height);
        }
    }

    fn splice(&mut self, old: Range<usize>, count: usize) {
        let top = &mut self.top;
        if old.end <= top.item && !old.is_empty() || old.is_empty() && old.start <= top.item {
            top.item = top.item - old.len() + count;
        } else if old.contains(&top.item) {
            *top = Top { item: old.start, down: px(0.) };
        }
        self.wanted = None;
        let gone: Vec<_> = self.items.splice(old, vec![Item::default(); count]).collect();
        gone.into_iter().for_each(|item| self.forget(item));
        self.top.item = self.top.item.min(self.items.len().saturating_sub(1));
        self.is_changed = true;
    }

    /// The same one, that may be higher or lower.
    fn changed(&mut self, item: usize) {
        let before = self.items[item];
        self.forget(before);
        self.items[item].is_known = false;
        self.is_changed = true;
    }

    /// By whoever looks at it. Never past its ends.
    fn scroll_by(&mut self, by: Pixels) {
        if self.items.is_empty() {
            return;
        }
        let Reach { at, furthest, .. } = self.reach();
        self.wanted = None;
        let to = (at + by).clamp(px(0.), furthest);
        self.move_by(to - at);
        self.follows = !self.goes_on && furthest - to <= NEARLY + self.room.1;
        self.is_changed = false;
    }

    fn move_by(&mut self, by: Pixels) {
        let mut top = Top { down: self.top.down + by, ..self.top };
        while top.down < px(0.) && top.item > 0 {
            top.item -= 1;
            top.down += self.height(top.item);
        }
        while top.item + 1 < self.items.len() && top.down >= self.height(top.item) {
            top.down -= self.height(top.item);
            top.item += 1;
        }
        self.top = top;
    }

    /// Those that are seen, each with how far down it starts, all of them measured by `measure`.
    fn place(&mut self, mut measure: impl FnMut(usize) -> Pixels) -> Vec<(usize, Pixels)> {
        let count = self.items.len();
        self.drawn = 0..0;
        if count == 0 {
            (self.top, self.follows) = (Top::default(), true);
            return Vec::new();
        }
        if let Some(item) = self.wanted.take() {
            self.put_in_middle(item, &mut measure);
        }
        if !(self.follows && self.is_changed) {
            // From the top one down, first those that are here already in what was measured.
            measure_if_new(self, self.top.item, &mut measure);
            self.move_by(px(0.));
            measure_if_new(self, self.top.item, &mut measure);
            let mut placed = Vec::new();
            let mut down = -self.top.down;
            for item in self.top.item..count {
                if down >= self.seen {
                    break;
                }
                measure_if_new(self, item, &mut measure);
                placed.push((item, down));
                down += self.height(item);
            }
            let is_past = placed.len() + self.top.item == count && down + self.room.1 < self.seen;
            // One that's seen got higher or lower by itself: at its end it stays there.
            if !is_past && !(self.follows && self.is_changed) {
                self.is_changed = false;
                return self.drawing(placed);
            }
        }
        // From the last one up.
        self.is_changed = false;
        let mut placed = Vec::new();
        let mut down = self.seen - self.room.1;
        for item in (0..count).rev() {
            if down <= px(0.) {
                break;
            }
            measure_if_new(self, item, &mut measure);
            down -= self.height(item);
            placed.push((item, down));
        }
        placed.reverse();
        if let Some((item, down)) = placed.first() {
            self.top = Top { item: *item, down: -*down };
        }
        self.follows = !self.goes_on;
        self.drawing(placed)
    }

    /// Or as near to it as there's something above.
    fn put_in_middle(&mut self, item: usize, measure: &mut impl FnMut(usize) -> Pixels) {
        measure_if_new(self, item, measure);
        let mut top = Top { item, down: -((self.seen - self.height(item)) / 2.).max(px(0.)) };
        while top.down < px(0.) && top.item > 0 {
            top.item -= 1;
            measure_if_new(self, top.item, measure);
            top.down += self.height(top.item);
        }
        if top.item == 0 {
            top.down = top.down.max(-self.room.0);
        }
        (self.top, self.follows) = (top, false);
    }

    fn drawing(&mut self, placed: Vec<(usize, Pixels)>) -> Vec<(usize, Pixels)> {
        let ends = placed.first().zip(placed.last());
        self.drawn = ends.map_or(0..0, |((first, _), (last, _))| *first..*last + 1);
        placed
    }

    /// The nearest to what's seen that isn't known: above first, where older ones come.
    fn next_unknown(&self) -> Option<usize> {
        let is_unknown = |item: &usize| !self.items[*item].is_known;
        let above = (0..self.drawn.start).rev().find(is_unknown);
        let below = (self.drawn.end..self.items.len()).find(is_unknown);
        match (above, below) {
            (Some(above), Some(below)) => {
                let is_above = self.drawn.start - above <= below - self.drawn.end + 1;
                Some(if is_above { above } else { below })
            }
            (above, below) => above.or(below),
        }
    }
}

fn measure_if_new(state: &mut State, item: usize, measure: &mut impl FnMut(usize) -> Pixels) {
    let height = measure(item);
    let before = state.items[item];
    if before != (Item { height: Some(height), is_known: true }) {
        state.is_changed |= before.is_known;
        state.measured(item, height);
    }
}

/// Kept by whoever has the things. Copies are the same.
#[derive(Clone)]
pub struct Column(Rc<RefCell<State>>);

impl Column {
    /// At its end. `room`: above the first and under the last.
    pub fn new(room: (Pixels, Pixels)) -> Self {
        let state = State { room, follows: true, is_changed: true, ..State::default() };
        Self(Rc::new(RefCell::new(state)))
    }

    /// Those are now so many others.
    pub fn splice(&self, old: Range<usize>, count: usize) {
        self.0.borrow_mut().splice(old, count);
    }

    pub fn changed(&self, item: usize) {
        self.0.borrow_mut().changed(item);
    }

    pub fn all_changed(&self) {
        let mut state = self.0.borrow_mut();
        (0..state.items.len()).for_each(|item| state.changed(item));
    }

    /// Whether it stays at its end once it's there.
    pub fn set_follows(&self, follows: bool) {
        let mut state = self.0.borrow_mut();
        state.goes_on = !follows;
        state.follows &= follows;
    }

    /// To its end, to stay there.
    pub fn to_end(&self) {
        let mut state = self.0.borrow_mut();
        (state.follows, state.is_changed) = (true, true);
    }

    /// In the middle of what's seen, if there's enough around it.
    pub fn show(&self, item: usize) {
        let mut state = self.0.borrow_mut();
        state.wanted = Some(item).filter(|item| *item < state.items.len());
    }

    pub fn is_at_end(&self) -> bool {
        self.0.borrow().follows
    }

    pub fn drawn(&self) -> Range<usize> {
        self.0.borrow().drawn.clone()
    }
}

impl Scrolled for Column {
    fn reach(&self, _: &App) -> Reach {
        self.0.borrow().reach()
    }

    fn scroll_by(&self, by: Pixels, _: &mut App) {
        self.0.borrow_mut().scroll_by(by);
    }
}

type Draw = dyn Fn(usize, &mut Window, &mut App) -> AnyElement;

/// `draw`: makes one of them. It mustn't ask `of` anything.
pub fn column(
    of: &Column,
    draw: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
) -> Drawn {
    Drawn { of: of.clone(), draw: Box::new(draw), style: StyleRefinement::default() }
}

pub struct Drawn {
    of: Column,
    draw: Box<Draw>,
    style: StyleRefinement,
}

impl Styled for Drawn {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for Drawn {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let all = size(relative(1.).into(), relative(1.).into());
        let mut style = Style { size: all, ..Style::default() };
        gpui::Refineable::refine(&mut style, &self.style);
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let mut state = self.of.0.borrow_mut();
        if state.width != bounds.size.width {
            state.width = bounds.size.width;
            (0..state.items.len()).for_each(|item| state.changed(item));
        }
        state.is_changed |= state.seen != bounds.size.height;
        state.seen = bounds.size.height;

        let room = size(AvailableSpace::Definite(bounds.size.width), AvailableSpace::MinContent);
        let mut made: Vec<(usize, AnyElement, Pixels)> = Vec::new();
        let placed = state.place(|item| {
            if let Some((.., height)) = made.iter().find(|(one, ..)| *one == item) {
                return *height;
            }
            let mut element = (self.draw)(item, window, cx);
            let height = element.layout_as_root(room, window, cx).height;
            made.push((item, element, height));
            height
        });

        // The others, while there's time.
        let started = Instant::now();
        while let Some(item) = state.next_unknown() {
            if started.elapsed() > SPARE {
                window.request_animation_frame();
                break;
            }
            let mut element = (self.draw)(item, window, cx);
            let height = element.layout_as_root(room, window, cx).height;
            state.measured(item, height);
        }
        drop(state);

        let mut shown = Vec::with_capacity(placed.len());
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (item, down) in placed {
                let Some(at) = made.iter().position(|(one, ..)| *one == item) else { continue };
                let (_, mut element, _) = made.swap_remove(at);
                element.prepaint_at(bounds.origin + point(px(0.), down), window, cx);
                shown.push(element);
            }
        });
        shown
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        shown: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            shown.iter_mut().for_each(|element| element.paint(window, cx));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each as high as `heights` says, 400 of it seen.
    struct Test {
        state: State,
        heights: Vec<f32>,
    }

    impl Test {
        fn new(heights: Vec<f32>) -> Self {
            let mut state = State {
                room: (px(16.), px(30.)),
                seen: px(400.),
                follows: true,
                ..State::default()
            };
            state.splice(0..0, heights.len());
            Self { state, heights }
        }

        /// Where each that's seen starts.
        fn place(&mut self) -> Vec<(usize, f32)> {
            let heights = &self.heights;
            let placed = self.state.place(|item| px(heights[item]));
            placed.into_iter().map(|(item, down)| (item, down.into())).collect()
        }

        fn measure_all(&mut self) {
            while let Some(item) = self.state.next_unknown() {
                self.state.measured(item, px(self.heights[item]));
            }
        }

        fn where_is(&mut self, item: usize) -> f32 {
            self.place().into_iter().find(|(one, _)| *one == item).expect("it's seen").1
        }
    }

    #[test]
    fn a_short_one_stands_at_the_bottom() {
        let mut test = Test::new(vec![50., 60.]);
        assert_eq!(test.place(), [(0, 260.), (1, 310.)]);
        assert_eq!(test.state.reach().furthest, px(0.));
        // Whatever it's asked to do.
        test.state.scroll_by(px(-100.));
        assert_eq!(test.place(), [(0, 260.), (1, 310.)]);
    }

    #[test]
    fn one_is_shown_in_the_middle() {
        let mut test = Test::new((0..60).map(|n| if n % 2 == 0 { 100. } else { 20. }).collect());
        test.place();
        // None of those around it were ever measured.
        test.state.wanted = Some(20);
        assert_eq!(test.where_is(20), 150.);
        assert!(!test.state.follows);
        assert_eq!(test.where_is(20), 150.);
        test.measure_all();
        assert_eq!(test.where_is(20), 150.);
        // At the ends there's nothing more to show.
        test.state.wanted = Some(1);
        assert_eq!(test.where_is(0), 16.);
        test.state.wanted = Some(59);
        assert_eq!(test.where_is(59), 350.);
        assert!(test.state.follows);
        // Higher than there's room: its start.
        test.heights[30] = 900.;
        test.state.changed(30);
        test.state.wanted = Some(30);
        assert_eq!(test.where_is(30), 0.);
    }

    #[test]
    fn it_starts_at_its_end_and_stays_there() {
        let mut test = Test::new(vec![100.; 50]);
        assert_eq!(test.where_is(49), 270.);
        test.heights.push(40.);
        test.state.splice(50..50, 1);
        assert_eq!(test.where_is(50), 330.);
        // The last one gets higher.
        test.heights[50] = 90.;
        test.state.changed(50);
        assert_eq!(test.where_is(50), 280.);
        // One does without anybody saying so: a picture came.
        test.heights[48] = 250.;
        assert_eq!(test.where_is(50), 280.);
        // Its room gets lower.
        (test.state.seen, test.state.is_changed) = (px(300.), true);
        assert_eq!(test.where_is(50), 180.);
    }

    #[test]
    fn whoever_reads_further_up_keeps_their_place() {
        let mut test = Test::new(vec![100.; 50]);
        test.place();
        test.measure_all();
        test.state.scroll_by(px(-1030.));
        assert!(!test.state.follows);
        let before = test.where_is(37);
        // One comes at the end, others above, one of them gets higher and one goes.
        test.heights.push(40.);
        test.state.splice(50..50, 1);
        assert_eq!(test.where_is(37), before);
        test.heights.splice(0..0, vec![33.; 50]);
        test.state.splice(0..0, 50);
        assert_eq!(test.where_is(87), before);
        test.measure_all();
        assert_eq!(test.where_is(87), before);
        test.heights[60] = 500.;
        test.state.changed(60);
        test.measure_all();
        assert_eq!(test.where_is(87), before);
        test.heights.remove(20);
        test.state.splice(20..21, 0);
        assert_eq!(test.where_is(86), before);
    }

    #[test]
    fn nothing_jumps_on_the_way_up_through_what_was_never_measured() {
        let mut test = Test::new((0..200).map(|n| 20. + (n * 37 % 90) as f32).collect());
        let mut seen = test.place();
        for _ in 0..300 {
            test.state.scroll_by(px(-40.));
            let now = test.place();
            for (item, down) in &now {
                if let Some((_, before)) = seen.iter().find(|(one, _)| one == item) {
                    let by = down - before;
                    assert!((0. ..=40.01).contains(&by), "{item} moved by {by}");
                }
            }
            seen = now;
        }
        test.state.scroll_by(px(-100_000.));
        assert!((test.where_is(0) - 16.).abs() < 0.01);
        assert!(test.state.reach().at < px(0.01));
    }

    #[test]
    fn near_its_end_is_at_its_end() {
        let mut test = Test::new(vec![100.; 50]);
        test.place();
        test.state.scroll_by(px(-34.));
        assert!(test.state.follows);
        assert_eq!(test.where_is(49), 304.);
        test.state.scroll_by(px(-1.));
        assert!(!test.state.follows);
        test.state.scroll_by(px(500.));
        assert!(test.state.follows);
        assert_eq!(test.where_is(49), 270.);
    }

    #[test]
    fn a_long_way_down_goes_no_further_than_the_end() {
        let mut test = Test::new(vec![100.; 50]);
        test.place();
        test.measure_all();
        assert_eq!(
            test.state.reach(),
            Reach { at: px(4646.), furthest: px(4646.), seen: px(400.) }
        );
        test.state.scroll_by(px(-4646.));
        assert_eq!(test.where_is(0), 16.);
        test.state.scroll_by(px(9999.));
        assert_eq!(test.where_is(49), 270.);
        // All but two go.
        test.heights.truncate(2);
        test.state.splice(2..50, 0);
        assert_eq!(test.place(), [(0, 170.), (1, 270.)]);
    }
}
