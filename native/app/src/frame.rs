//! All that's in the window: its title bar, the page under it, and its edges, which make it bigger and smaller.

use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, Bounds, Context, CursorStyle, Decorations, DismissEvent,
    DispatchPhase, Entity, EntityId, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseEvent, MouseMoveEvent, MouseUpEvent, NavigationDirection,
    Pixels, PlatformInput, Point, Render, ResizeEdge, ScrollEvent, Subscription, Window, canvas,
    deferred, div, point, prelude::*, px, relative,
};

use crate::assets::FONT;
use crate::card::Card;
use crate::connection::Connection;
use crate::home::Home;
use crate::look::{self, Looks};
use crate::menu::Menu;
use crate::pages::{Pages, Turned, Uncover};
use crate::saved::SavedFiles;
use crate::title_bar::TitleBar;
use crate::toast::Toasts;
use crate::ui::{TEXT, colour};

/// What can lie over the page: a dialog, or something as large as the window.
pub trait Over: Render + Focusable + EventEmitter<DismissEvent> {
    /// Its own: it has the keyboard when nothing in it does.
    fn own_focus(&self) -> &FocusHandle;

    /// Going back only closes it.
    fn is_page(&self) -> bool {
        false
    }

    /// It's over the title bar too.
    fn is_all(&self) -> bool {
        false
    }
}

/// How near an edge the pointer has to be.
const EDGE: f32 = 5.;
/// How far a corner goes along its edges.
const CORNER: f32 = 14.;

/// What's under the title bar.
#[derive(Clone)]
pub struct Page {
    view: AnyView,
    /// Has the keyboard when nothing else does: it may be something else each time.
    focus: Rc<dyn Fn(&App) -> FocusHandle>,
}

impl Page {
    pub fn new<V: Render + Focusable>(view: Entity<V>) -> Self {
        let has = view.clone();
        Self { focus: Rc::new(move |cx| has.focus_handle(cx)), view: view.into() }
    }

    pub fn focus(&self, cx: &App) -> FocusHandle {
        (self.focus)(cx)
    }

    pub fn view(&self) -> &AnyView {
        &self.view
    }
}

pub struct Frame {
    bar: Entity<TitleBar>,
    page: Page,
    toasts: Entity<Toasts>,
    saved: Entity<SavedFiles>,
    menu: Option<OpenMenu>,
    card: Option<OpenCard>,
    /// The last one's on top.
    over: Vec<OpenOver>,
    /// Where the pointer was as the last of them opened.
    covered_at: Point<Pixels>,
}

struct OpenOver {
    view: AnyView,
    focus: FocusHandle,
    is_page: bool,
    is_all: bool,
    /// Who has the keyboard again afterwards.
    before: Option<FocusHandle>,
    _closed: Subscription,
}

/// Somebody's card. It steps aside while something's over the page.
struct OpenCard {
    card: Entity<Card>,
    /// Who has the keyboard again afterwards.
    before: Option<FocusHandle>,
    _closed: Subscription,
}

struct OpenMenu {
    menu: Entity<Menu>,
    /// Who has the keyboard again afterwards.
    before: Option<FocusHandle>,
    _closed: Subscription,
}

impl Frame {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        window.observe_window_appearance(|_, cx| look::follow_system(cx)).detach();
        cx.observe_window_activation(window, |_, window, cx| {
            let is_in_front = window.is_window_active();
            if is_in_front {
                look::check_season(cx);
            }
            Self::is_in_front(is_in_front, cx);
        })
        .detach();
        Self::is_in_front(window.is_window_active(), cx);
        cx.on_release(|_, cx| Self::is_in_front(false, cx)).detach();
        // What had it is gone from the screen: keys would go nowhere.
        cx.on_focus_lost(window, |frame, window, cx| {
            let focus = match frame.over.last() {
                Some(open) => open.focus.clone(),
                None => frame.page.focus(cx),
            };
            focus.focus(window, cx);
            // This is told of while it's drawn, and what changes then isn't drawn by itself.
            cx.defer_in(window, |_, window, _| window.refresh());
        })
        .detach();
        window.focus(&page.focus(cx), cx);
        // Whatever's over a page is about something on it.
        let pages = Pages::of(cx);
        cx.subscribe_in(&pages, window, |frame, _, _: &Turned, window, cx| {
            frame.close_menu(window, cx);
            frame.close_all(window, cx);
        })
        .detach();
        cx.subscribe_in(&pages, window, |frame, _, _: &Uncover, window, cx| {
            frame.close_menu(window, cx);
            if let Some(open) = frame.over.last() {
                let id = open.view.entity_id();
                frame.close_over(id, window, cx);
            }
        })
        .detach();
        Self {
            bar: cx.new(|cx| TitleBar::new(window, cx)),
            page,
            toasts: Toasts::of(cx),
            saved: SavedFiles::of(cx),
            menu: None,
            card: None,
            over: Vec::new(),
            covered_at: Point::default(),
        }
    }

    fn is_in_front(is_in_front: bool, cx: &mut App) {
        Connection::of(cx).update(cx, |connection, cx| connection.set_in_front(is_in_front, cx));
        if !is_in_front && let Some(home) = Home::of(cx) {
            home.read(cx).save_now();
        }
    }

    pub fn has_dialog(&self) -> bool {
        !self.over.is_empty()
    }

    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    pub fn show_menu(&mut self, menu: Entity<Menu>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(window, cx);
        let before = window.focused(cx);
        window.focus(&menu.focus_handle(cx), cx);
        let closed = cx.subscribe_in(&menu, window, |frame, menu, _: &DismissEvent, window, cx| {
            if frame.menu.as_ref().is_some_and(|open| &open.menu == menu) {
                frame.close_menu(window, cx);
            }
        });
        self.menu = Some(OpenMenu { menu, before, _closed: closed });
        cx.notify();
    }

    pub fn show_card(&mut self, card: Entity<Card>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_card(window, cx);
        let before = window.focused(cx);
        window.focus(&card.focus_handle(cx), cx);
        let closed = cx.subscribe_in(&card, window, |frame, card, _: &DismissEvent, window, cx| {
            if frame.card.as_ref().is_some_and(|open| &open.card == card) {
                frame.close_card(window, cx);
            }
        });
        self.card = Some(OpenCard { card, before, _closed: closed });
        cx.notify();
    }

    fn close_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(OpenCard { card, before, .. }) = self.card.take() else { return };
        // Unless something else has it by now.
        if card.focus_handle(cx).contains_focused(window, cx)
            && let Some(before) = before
        {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(OpenMenu { menu, before, .. }) = self.menu.take() else { return };
        // Unless what was picked gave it to something else.
        if menu.focus_handle(cx).is_focused(window)
            && let Some(before) = before
        {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    pub fn show_over<V: Over>(
        &mut self,
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_menu(window, cx);
        let before = window.focused(cx);
        window.focus(&view.focus_handle(cx), cx);
        let closed = cx.subscribe_in(&view, window, |frame, view, _: &DismissEvent, window, cx| {
            frame.close_over(view.entity_id(), window, cx);
        });
        let (focus, is_page, is_all) = {
            let it = view.read(cx);
            (it.own_focus().clone(), it.is_page(), it.is_all())
        };
        self.covered_at = window.mouse_position();
        self.over.push(OpenOver {
            view: view.into(),
            focus,
            is_page,
            is_all,
            before,
            _closed: closed,
        });
        self.covers(cx);
    }

    fn close_over(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.over.iter().position(|open| open.view.entity_id() == id) else {
            return;
        };
        let closed = self.over.remove(at);
        // The one over it goes back to where this one would have.
        if let Some(over) = self.over.get_mut(at) {
            over.before = closed.before;
        } else if closed.focus.contains_focused(window, cx)
            && let Some(before) = closed.before
        {
            window.focus(&before, cx);
        }
        self.covers(cx);
    }

    fn close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(open) = self.over.last() {
            let id = open.view.entity_id();
            self.close_over(id, window, cx);
        }
    }

    /// Whether going back closes something now.
    fn covers(&self, cx: &mut Context<Self>) {
        let is_covered = self.over.last().is_some_and(|open| open.is_page);
        Pages::of(cx).update(cx, |pages, cx| pages.set_covered(is_covered, cx));
        cx.notify();
    }
}

/// Something was opened over what the pointer's on, and it hasn't moved since: the toolkit still takes it to be there.
pub fn is_just_covered(window: &Window, cx: &App) -> bool {
    window.root::<Frame>().flatten().is_some_and(|frame| {
        let frame = frame.read(cx);
        !frame.over.is_empty() && frame.covered_at == window.mouse_position()
    })
}

/// Opens one over what's there.
pub fn open_over<V: Over>(view: Entity<V>, window: &mut Window, cx: &mut App) {
    if let Some(Some(frame)) = window.root::<Frame>() {
        // After the click that asked for it, which gives the keyboard to what was clicked.
        window.defer(cx, move |window, cx| {
            frame.update(cx, |frame, cx| frame.show_over(view, window, cx))
        });
    }
}

/// Tab in what's over the page, `within` being its own: to the next thing in it, and round its end, not on into the page
/// behind.
pub fn keep_inside(within: &FocusHandle, is_back: bool, window: &mut Window, cx: &mut App) {
    let from = window.focused(cx);
    let mut first_outside = None;
    loop {
        if is_back {
            window.focus_prev(cx)
        } else {
            window.focus_next(cx)
        }
        let now = window.focused(cx);
        if now.is_none() || now == from || within.contains_focused(window, cx) {
            return;
        }
        // Round the whole window, and nothing in there.
        if now == first_outside {
            return window.focus(within, cx);
        }
        first_outside = first_outside.or(now);
    }
}

/// The mouse's own buttons for back and forward, wherever it is: over a dialog too.
fn side_buttons() -> impl IntoElement {
    let listen = |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        window.on_mouse_event(|event: &MouseUpEvent, phase, _, cx| {
            let MouseButton::Navigate(direction) = event.button else { return };
            if phase == DispatchPhase::Capture {
                Pages::of(cx).update(cx, |pages, cx| match direction {
                    NavigationDirection::Back => pages.back(cx),
                    NavigationDirection::Forward => pages.forward(cx),
                });
            }
        });
    };
    canvas(|_, _, _| {}, listen).absolute()
}

/// Whatever's done with the keyboard or the mouse, wherever it goes: somebody's there.
fn hears_input() -> impl IntoElement {
    fn hears<E: MouseEvent>(window: &mut Window) {
        window.on_mouse_event(|_: &E, phase, _, cx| is_input(phase, cx));
    }
    fn is_input(phase: DispatchPhase, cx: &mut App) {
        if phase == DispatchPhase::Capture {
            Connection::of(cx).read(cx).input();
        }
    }
    let listen = |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        window.on_mouse_event(|event: &MouseMoveEvent, phase, _, cx| {
            if event.position != OUTSIDE {
                is_input(phase, cx);
            }
        });
        hears::<MouseDownEvent>(window);
        hears::<ScrollEvent>(window);
        window.on_key_event(|_: &KeyDownEvent, phase, _, cx| is_input(phase, cx));
    };
    canvas(|_, _, _| {}, listen).absolute()
}

/// Where the pointer's said to be once it has left the window.
const OUTSIDE: Point<Pixels> = point(px(-1.), px(-1.));

/// As [`hears_leaving`] last knew it.
#[derive(Default)]
struct Pointer {
    was_here: bool,
    /// One of its buttons is.
    is_held: bool,
}

/// A hint only goes when the pointer moves somewhere else in the window. One that leaves the window is told to have:
/// it's drawn again then. Not while a button's held, as what's dragged still follows it out there.
pub fn hears_leaving(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let pointer = window.use_keyed_state("pointer", cx, |_, _| Pointer::default());
    let listen = move |_: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
        let is_here = window.is_window_hovered();
        // Once: that it's back isn't always said, and it's only known by its moving then.
        let has_left = pointer.update(cx, |it, _| {
            let has_left = it.was_here && !is_here && !it.is_held;
            it.was_here = is_here || it.was_here && it.is_held;
            has_left
        });
        if has_left {
            window.defer(cx, move |window, cx| {
                let outside = MouseMoveEvent { position: OUTSIDE, ..MouseMoveEvent::default() };
                window.dispatch_event(PlatformInput::MouseMove(outside), cx);
            });
        }
        let pressed = pointer.clone();
        window.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                pressed.update(cx, |it, _| it.is_held = true);
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                pointer.update(cx, |it, _| it.is_held = false);
            }
        });
    };
    canvas(|_, _, _| {}, listen).absolute()
}

/// Windows has its own edges, outside the window.
pub fn edges(window: &Window) -> Vec<AnyElement> {
    let Decorations::Client { tiling } = window.window_decorations() else { return Vec::new() };
    if cfg!(windows) || !window.is_resizable() {
        return Vec::new();
    }
    let (top, bottom, left, right) = (!tiling.top, !tiling.bottom, !tiling.left, !tiling.right);
    let edge = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div().id((id, edge as usize)).absolute().occlude().cursor(cursor).on_mouse_down(
            MouseButton::Left,
            move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            },
        )
    };
    let (thin, corner) = (px(EDGE), px(CORNER));
    let (across, along) = (CursorStyle::ResizeLeftRight, CursorStyle::ResizeUpDown);
    let (falling, rising) =
        (CursorStyle::ResizeUpLeftDownRight, CursorStyle::ResizeUpRightDownLeft);
    let row = |at| edge("side", at, along).left_0().w_full().h(thin);
    let column = |at| edge("side", at, across).top_0().h_full().w(thin);
    let mut edges = vec![
        (top, row(ResizeEdge::Top).top_0()),
        (bottom, row(ResizeEdge::Bottom).bottom_0()),
        (left, column(ResizeEdge::Left).left_0()),
        (right, column(ResizeEdge::Right).right_0()),
    ];
    // Over those, and as thin, so that nothing in a corner of the page is out of reach.
    for (id, width, height) in [("corner-x", corner, thin), ("corner-y", thin, corner)] {
        let piece = |at, cursor| edge(id, at, cursor).w(width).h(height);
        edges.extend([
            (top && left, piece(ResizeEdge::TopLeft, falling).top_0().left_0()),
            (top && right, piece(ResizeEdge::TopRight, rising).top_0().right_0()),
            (bottom && left, piece(ResizeEdge::BottomLeft, rising).bottom_0().left_0()),
            (bottom && right, piece(ResizeEdge::BottomRight, falling).bottom_0().right_0()),
        ]);
    }
    edges
        .into_iter()
        .filter(|(is_free, _)| *is_free)
        .map(|(_, edge)| edge.into_any_element())
        .collect()
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let is_all = self.over.iter().any(|open| open.is_all);
        let edges = if is_all { Vec::new() } else { edges(window) };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(colour(colours.bg_base))
            .text_color(colour(colours.fg))
            .font_family(FONT)
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(side_buttons())
            .child(hears_input())
            .child(hears_leaving(window, cx))
            // What has a use of its own for it doesn't let it get here.
            .on_key_down(|key, window, cx| {
                if crate::selecting::key(key, window, cx) {
                    return;
                }
                let held = key.keystroke.modifiers;
                if key.keystroke.key != "tab" || held.control || held.alt || held.platform {
                    return;
                }
                if held.shift { window.focus_prev(cx) } else { window.focus_next(cx) }
            })
            .when(!is_all, |it| it.child(self.bar.clone()))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.page.view.clone())
                    // Over whatever the page itself puts on top.
                    .children(
                        (!self.saved.read(cx).is_empty()).then(|| deferred(self.saved.clone())),
                    )
                    .children(self.over.iter().map(|open| deferred(open.view.clone()))),
            )
            .children(
                self.card.as_ref().filter(|_| self.over.is_empty()).map(|open| open.card.clone()),
            )
            .children(self.menu.as_ref().map(|open| open.menu.clone()))
            .when(!self.toasts.read(cx).is_empty(), |it| {
                it.child(deferred(self.toasts.clone()).with_priority(2))
            })
            .children(edges.into_iter().map(|edge| deferred(edge).with_priority(3)))
    }
}
