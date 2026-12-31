//! Everything under the title bar once somebody's logged in (`Layout.jsx`): the rail, the list beside it, which can be made
//! wider and narrower, and the page.

use gpui::{
    AnyView, App, Bounds, Context, CursorStyle, DispatchPhase, Entity, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, Orientation, Pixels, Render, Role,
    Window, canvas, deferred, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use voicaw_client::pages::Route;
use voicaw_client::theme::SIDEBAR_WIDTH;

use crate::calling::elsewhere::Elsewhere;
use crate::calling::ringing::Ringing;
use crate::connection::Strip;
use crate::film::Away;
use crate::frame::Page;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::notices::WrongCodes;
use crate::pages::Pages;
use crate::rail::{self, Rail};
use crate::ui::{colour, tip};
use crate::watch_party;

/// What the list's width can be.
const NARROWEST: f32 = 200.;
const WIDEST: f32 = 420.;
/// The page is never squeezed to less by it.
const PAGE: f32 = 360.;

/// What a route looks like.
pub struct Shown {
    pub page: Page,
    /// Beside the rail: the conversations, a guild's channels or Settings' pages.
    pub list: Option<List>,
}

pub struct List {
    pub view: AnyView,
    /// Under it, and under the rail: who's logged in.
    pub foot: Option<AnyView>,
}

/// Views that are there already can be given again.
type Shows = Box<dyn FnMut(&Route, &mut Window, &mut App) -> Shown>;

pub struct Layout {
    /// Around all of it: whether the keyboard's in here.
    focus: FocusHandle,
    pages: Entity<Pages>,
    shows: Shows,
    shown: Option<(Route, Shown)>,
    rail: Entity<Rail>,
    strip: Entity<Strip>,
    wrong_codes: Entity<WrongCodes>,
    corner: Entity<Away>,
    /// Once there can be calls.
    ringing: Option<Entity<Ringing>>,
    elsewhere: Option<Entity<Elsewhere>>,
    /// What's watched together while its page isn't open.
    party: Option<Entity<watch_party::Away>>,
    edge: FocusHandle,
    /// While the list's edge is dragged. It's kept once it's let go.
    dragged: Option<Dragged>,
}

#[derive(Clone, Copy)]
struct Dragged {
    from: f32,
    width_before: f32,
    width: f32,
}

fn fitted(width: f32, window: f32) -> f32 {
    let widest = (window - rail::WIDTH - PAGE).clamp(NARROWEST, WIDEST);
    width.round().clamp(NARROWEST, widest)
}

impl Layout {
    /// `shows` is asked for each page as it's opened.
    pub fn new(
        shows: impl FnMut(&Route, &mut Window, &mut App) -> Shown + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let pages = Pages::of(cx);
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        Self {
            focus: cx.focus_handle(),
            pages,
            shows: Box::new(shows),
            shown: None,
            rail: cx.new(Rail::new),
            strip: cx.new(Strip::new),
            wrong_codes: cx.new(WrongCodes::new),
            corner: Away::of(cx),
            ringing: None,
            elsewhere: None,
            party: None,
            edge: cx.focus_handle().tab_stop(true),
            dragged: None,
        }
    }

    fn turn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(route) = self.pages.read(cx).now().cloned() else {
            self.shown = None;
            return;
        };
        // It's told what's beside it by itself.
        if let Some((shown, _)) = self.shown.as_mut().filter(|(shown, _)| shown.is_page_of(&route))
        {
            *shown = route;
            return;
        }
        let had_keyboard = self.focus.contains_focused(window, cx);
        let shown = (self.shows)(&route, window, cx);
        if had_keyboard {
            window.focus(&shown.page.focus(cx), cx);
        }
        self.shown = Some((route, shown));
    }

    /// The one that was chosen comes back when the window's wide enough for it again.
    fn width(&self, window: &Window, cx: &App) -> f32 {
        let chosen = match self.dragged {
            Some(dragged) => dragged.width,
            None => cx.settings().list_width.unwrap_or(SIDEBAR_WIDTH),
        };
        fitted(chosen, window.viewport_size().width.into())
    }

    fn keep_width(width: f32, cx: &mut App) {
        cx.change_settings(|settings| {
            settings.list_width = (width != SIDEBAR_WIDTH).then_some(width);
        });
    }

    fn on_edge_key(&mut self, key: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (now, held) = (self.width(window, cx), key.keystroke.modifiers);
        let step = if held.shift { 40. } else { 10. };
        let width = match key.keystroke.key.as_str() {
            _ if held.control || held.alt || held.platform => return,
            "left" => now - step,
            "right" => now + step,
            "home" => NARROWEST,
            "end" => WIDEST,
            _ => return,
        };
        cx.stop_propagation();
        Self::keep_width(fitted(width, window.viewport_size().width.into()), cx);
    }

    /// Over the list's right edge, a line when it's under the pointer, dragged, or has the keyboard.
    fn edge(
        &self,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_lit = self.dragged.is_some()
            || (self.edge.is_focused(window) && window.last_input_was_keyboard());
        let accent = colour(cx.side_colours().accent);
        let line = div().absolute().top_0().bottom_0().left(px(2.)).w(px(2.));
        div()
            .id("list-edge")
            .named("list-edge")
            .group("list-edge")
            .role(Role::Splitter)
            .aria_label(cx.t("app.sidebar.resize"))
            .aria_orientation(Orientation::Vertical)
            .aria_min_numeric_value(NARROWEST.into())
            .aria_max_numeric_value(WIDEST.into())
            .aria_numeric_value(width.into())
            .tooltip(tip(cx.t("app.sidebar.dragToResize")))
            .track_focus(&self.edge)
            .on_key_down(cx.listener(Self::on_edge_key))
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(-3.))
            .w(px(6.))
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|layout, press: &gpui::MouseDownEvent, window, cx| {
                    // The keyboard stays where it is.
                    window.prevent_default();
                    if press.click_count == 2 {
                        layout.dragged = None;
                        Self::keep_width(SIDEBAR_WIDTH, cx);
                        return;
                    }
                    let (width, from) = (layout.width(window, cx), press.position.x.into());
                    layout.dragged = Some(Dragged { from, width_before: width, width });
                    cx.notify();
                }),
            )
            .child(if is_lit {
                line.bg(accent)
            } else {
                line.group_hover("list-edge", move |it| it.bg(accent))
            })
    }

    /// Hears where the pointer goes while the edge is dragged, outside the window too. Always there, as quick hands
    /// are ahead of the next picture.
    fn follow(cx: &Context<Self>) -> impl IntoElement + use<> {
        let layout = cx.entity();
        let listen = move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let moved = layout.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && moved.read(cx).dragged.is_some() {
                    cx.stop_propagation();
                    moved.update(cx, |layout, cx| layout.drag(event, window, cx));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    layout.update(cx, |layout, cx| layout.let_go(cx));
                }
            });
        };
        canvas(|_, _, _| {}, listen).absolute()
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            return self.let_go(cx);
        }
        let Some(dragged) = &mut self.dragged else { return };
        let width = dragged.width_before + f32::from(event.position.x) - dragged.from;
        let width = fitted(width, window.viewport_size().width.into());
        if dragged.width != width {
            dragged.width = width;
            cx.notify();
        }
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        if let Some(dragged) = self.dragged.take() {
            if dragged.width != dragged.width_before {
                Self::keep_width(dragged.width, cx);
            }
            cx.notify();
        }
    }

    fn side(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colours = cx.side_colours();
        let list = self.shown.as_ref().and_then(|(_, shown)| shown.list.as_ref());
        let width = list.map(|_| self.width(window, cx));
        // What scrolls under the foot isn't cut off in a hard line.
        let fades = |behind| {
            let behind = colour(behind);
            div().h_full().bg(linear_gradient(
                0.,
                linear_color_stop(behind, 0.),
                linear_color_stop(behind.opacity(0.), 1.),
            ))
        };
        let columns = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .child(self.rail.clone())
            .children(list.zip(width).map(|(list, width)| {
                div().named("list").flex_none().w(px(width)).h_full().child(list.view.clone())
            }))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(10.))
                    .flex()
                    .child(fades(colours.bg_rail).flex_none().w(px(rail::WIDTH)))
                    .child(fades(colours.bg_base).flex_1()),
            );
        let foot = list.and_then(|list| list.foot.clone());
        div()
            .relative()
            .flex_none()
            .w(px(rail::WIDTH + width.unwrap_or_default()))
            .h_full()
            .flex()
            .flex_col()
            .bg(colour(colours.bg_base))
            .text_color(colour(colours.fg))
            // The rail goes on behind the foot.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(rail::WIDTH))
                    .bg(colour(colours.bg_rail)),
            )
            .child(columns)
            .children(foot.map(|foot| div().relative().flex_none().w_full().child(foot)))
            // Over the page's own edge too.
            .children(width.map(|width| deferred(self.edge(width, window, cx))))
    }
}

impl Focusable for Layout {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.shown {
            Some((_, shown)) => shown.page.focus(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for Layout {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.turn(window, cx);
        if self.ringing.is_none()
            && let Some(home) = Home::of(cx)
            && let Some(calling) = home.read(cx).calling().cloned()
        {
            if let Some(watch) = home.read(cx).watch_party().cloned() {
                let party = cx.new(|cx| watch_party::Away::new(watch, &calling, window, cx));
                self.party = Some(party);
            }
            self.ringing = Some(cx.new(|cx| Ringing::new(home.clone(), calling.clone(), cx)));
            self.elsewhere = Some(cx.new(|cx| Elsewhere::new(home, calling, cx)));
        }
        let page = self.shown.as_ref().map(|(_, shown)| shown.page.view().clone());
        div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .flex()
            .child(self.side(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.strip.clone())
                    .child(div().named("page").flex_1().min_h_0().w_full().children(page)),
            )
            .child(Self::follow(cx))
            .child(self.wrong_codes.clone())
            .child(deferred(self.corner.clone()))
            .children(self.elsewhere.clone().map(deferred))
            .children(self.party.clone().map(deferred))
            .children(self.ringing.clone().map(deferred))
            // The pointer stays the arrows it was, wherever it goes, and nothing under it lights up.
            .when(self.dragged.is_some_and(|it| it.width != it.width_before), |it| {
                let over = div().absolute().inset_0().occlude();
                it.child(deferred(over.cursor(CursorStyle::ResizeLeftRight)).with_priority(3))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `client/src/utils/sidebarWidth.test.js`.
    #[test]
    fn the_list_leaves_room_for_the_page() {
        assert_eq!(fitted(260., 1280.), 260.);
        assert_eq!(fitted(100., 1280.), 200.);
        assert_eq!(fitted(900., 1280.), 420.);
        assert_eq!(fitted(260.6, 1280.), 261.);
        assert_eq!(fitted(400., 700.), 268.);
        assert_eq!(fitted(400., 480.), 200.);
    }
}
