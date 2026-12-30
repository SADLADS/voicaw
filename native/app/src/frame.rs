//! All that's in the window: its title bar, the page under it, and its edges, which make it bigger and smaller.

use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, Bounds, Context, CursorStyle, Decorations, DismissEvent,
    DispatchPhase, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseEvent, MouseMoveEvent, MouseUpEvent, NavigationDirection, Pixels, Render, ResizeEdge,
    ScrollEvent, Subscription, Window, canvas, deferred, div, prelude::*, px, relative,
};

use crate::assets::FONT;
use crate::connection::Connection;
use crate::dialog::Dialog;
use crate::home::Home;
use crate::look::{self, Looks};
use crate::menu::Menu;
use crate::pages::{Pages, Turned};
use crate::title_bar::TitleBar;
use crate::toast::Toasts;
use crate::ui::{TEXT, colour};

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
    menu: Option<OpenMenu>,
    /// The last one's on top.
    dialogs: Vec<OpenDialog>,
}

struct OpenDialog {
    dialog: Entity<Dialog>,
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
            let focus = match frame.dialogs.last() {
                Some(open) => open.dialog.read(cx).focus.clone(),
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
            while let Some(open) = frame.dialogs.last() {
                let dialog = open.dialog.clone();
                frame.close_dialog(&dialog, window, cx);
            }
        })
        .detach();
        Self {
            bar: cx.new(|cx| TitleBar::new(window, cx)),
            page,
            toasts: Toasts::of(cx),
            menu: None,
            dialogs: Vec::new(),
        }
    }

    fn is_in_front(is_in_front: bool, cx: &mut App) {
        Connection::of(cx).update(cx, |connection, _| connection.set_in_front(is_in_front));
        if !is_in_front && let Some(home) = Home::of(cx) {
            home.read(cx).save_now();
        }
    }

    pub fn has_dialog(&self) -> bool {
        !self.dialogs.is_empty()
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

    pub fn show_dialog(
        &mut self,
        dialog: Entity<Dialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_menu(window, cx);
        let before = window.focused(cx);
        window.focus(&dialog.focus_handle(cx), cx);
        let closed =
            cx.subscribe_in(&dialog, window, |frame, dialog, _: &DismissEvent, window, cx| {
                frame.close_dialog(dialog, window, cx);
            });
        self.dialogs.push(OpenDialog { dialog, before, _closed: closed });
        cx.notify();
    }

    fn close_dialog(
        &mut self,
        dialog: &Entity<Dialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.dialogs.iter().position(|open| &open.dialog == dialog) else { return };
        let closed = self.dialogs.remove(at);
        // The one over it goes back to where this one would have.
        if let Some(over) = self.dialogs.get_mut(at) {
            over.before = closed.before;
        } else if closed.dialog.read(cx).has_keyboard(window, cx)
            && let Some(before) = closed.before
        {
            window.focus(&before, cx);
        }
        cx.notify();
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
        hears::<MouseMoveEvent>(window);
        hears::<MouseDownEvent>(window);
        hears::<ScrollEvent>(window);
        window.on_key_event(|_: &KeyDownEvent, phase, _, cx| is_input(phase, cx));
    };
    canvas(|_, _, _| {}, listen).absolute()
}

/// Windows has its own edges, outside the window.
fn edges(window: &Window) -> Vec<AnyElement> {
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
            .child(self.bar.clone())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.page.view.clone())
                    // Over whatever the page itself puts on top.
                    .children(self.dialogs.iter().map(|open| deferred(open.dialog.clone()))),
            )
            .children(self.menu.as_ref().map(|open| open.menu.clone()))
            .when(!self.toasts.read(cx).is_empty(), |it| {
                it.child(deferred(self.toasts.clone()).with_priority(2))
            })
            .children(edges(window).into_iter().map(|edge| deferred(edge).with_priority(3)))
    }
}
