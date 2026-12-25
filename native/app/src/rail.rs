//! The narrow strip down the left (`Sidebar.jsx`): the bird, which goes to the direct messages, and under it the guilds.

use std::time::{Duration, Instant};

use gpui::{
    BoxShadow, Context, Div, Entity, Render, Role, ScrollHandle, Transformation, Window, div, img,
    pattern_slash, prelude::*, px, rgb, size,
};
use voicaw_client::pages::Route;
use voicaw_client::theme::{DURATION_BASE, HEADER_HEIGHT, Theme};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::pages::Pages;
use crate::scroll::{Bar, scrolls};
use crate::ui::{Moves, colour, ease, falls, icon, moving, tip};

pub const WIDTH: f32 = 72.;

const TURNS: Moves = Moves { lasts: Duration::from_millis(280), ease: [0.45, 0.05, 0.55, 0.95] };
const POPS: Duration = Duration::from_millis(160);

pub struct Rail {
    pages: Entity<Pages>,
    popped: Option<Instant>,
    scroll: ScrollHandle,
}

impl Rail {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let pages = Pages::of(cx);
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        Self { pages, popped: None, scroll: ScrollHandle::new() }
    }

    /// It looks to the left where the server can't read what's written, and to the right everywhere else.
    fn bird(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let route = self.pages.read(cx).now();
        let is_open = route.is_some_and(Route::is_direct);
        let is_turned = !route.is_some_and(Route::is_encrypted);
        // As if round its own middle, seen from the front.
        let turned = moving("turn", if is_turned { 1. } else { 0. }, TURNS, window, cx);
        let across = (turned * std::f32::consts::PI).cos();
        let popped = match self.popped.map(|since| since.elapsed().div_duration_f32(POPS)) {
            Some(gone) if gone < 1. && !cx.reduce_motion() => {
                window.request_animation_frame();
                let there = ease([0., 0., 0.58, 1.], gone);
                1. + 0.12 * (1. - (2. * there - 1.).abs())
            }
            _ => 1.,
        };
        // With room above it for what it wears.
        let (side, down) = match cx.theme() {
            Theme::Christmas => (38., 4.),
            Theme::Halloween => (34., 7.),
            _ => (38., 0.),
        };
        let focus = own_focus("bird".into(), window, cx).tab_stop(true);
        let label = cx.t("app.sidebar.directMessages");
        let bird = div()
            .id("bird")
            .named("bird")
            .role(Role::Link)
            .aria_label(label.clone())
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .top(px(down))
            .size(px(side))
            .cursor_pointer()
            .on_click(cx.listener(|rail, _, _, cx| {
                rail.popped = Some(Instant::now());
                if !rail.pages.read(cx).now().is_some_and(Route::is_direct) {
                    rail.pages.update(cx, Pages::go_to_direct);
                }
                cx.notify();
            }))
            .child(
                icon(icon::BIRD)
                    .size_full()
                    .text_color(colour(cx.side_colours().logo))
                    .with_transformation(Transformation::scale(size(across * popped, popped))),
            )
            .children(hat(cx.theme(), side, across, popped))
            .children(ring(&focus, side / 4., 0., window, cx));
        item("bird-item", false, is_open, window, cx)
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .items_center()
            .child(bird)
    }
}

/// It goes over the bird, a little past it, and turns with it. `side`: the bird's.
fn hat(theme: Theme, side: f32, across: f32, popped: f32) -> Option<impl IntoElement> {
    // In the bird's own widths: how far it goes from the bird's middle to the left, right and up, and its height.
    let (front, behind, left, right, up, height) = match theme {
        Theme::Christmas => {
            (icon::HAT_CHRISTMAS, icon::HAT_CHRISTMAS_TURNED, 0.5, 0.6144, 0.6812, 1.1525)
        }
        Theme::Halloween => {
            (icon::HAT_HALLOWEEN, icon::HAT_HALLOWEEN_TURNED, 0.5, 0.5, 0.8595, 1.3308)
        }
        _ => return None,
    };
    let (path, left, right) =
        if across < 0. { (behind, right, left) } else { (front, left, right) };
    let wide = side * popped * across.abs();
    let tall = side * popped;
    Some(
        img(path)
            .absolute()
            .left(px(side / 2. - left * wide))
            .top(px(side / 2. - up * tall))
            .w(px((left + right) * wide))
            .h(px(height * tall))
            .object_fit(gpui::ObjectFit::Fill),
    )
}

/// One of the rail's, with the mark at its left that says it's open or has something new, and grows under the pointer.
fn item(
    id: &'static str,
    is_unread: bool,
    is_open: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> gpui::Stateful<Div> {
    let under = window.use_keyed_state((id, 0_u32), cx, |_, _| false);
    let is_under = *under.read(cx);
    div()
        .id(id)
        .relative()
        .w_full()
        .flex()
        .justify_center()
        .on_hover(move |now, _, cx| {
            under.update(cx, |under, cx| {
                *under = *now;
                cx.notify();
            });
        })
        .child(mark(id, is_unread, is_open, is_under, window, cx))
}

fn mark(
    id: &'static str,
    is_unread: bool,
    is_open: bool,
    is_under: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    const MOVES: Moves =
        Moves { lasts: Duration::from_millis(DURATION_BASE as u64), ease: [0.23, 1., 0.32, 1.] };
    let long = match (is_open, is_under) {
        (true, _) => 40.,
        (false, true) => 20.,
        (false, false) => 8.,
    };
    let is_there = is_open || is_under || is_unread;
    let height = moving((id, 1_u32), long, MOVES, window, cx);
    let shown = moving((id, 2_u32), if is_there { 1. } else { 0. }, MOVES, window, cx);
    let colours = cx.side_colours();
    // Half of it's past the window's edge.
    let mark = div().w(px(8.)).h(px(height)).rounded(px(4.));
    let mark = match cx.theme() {
        // A candy cane.
        Theme::Christmas => {
            const STRIPE: f32 = 3. * std::f32::consts::SQRT_2;
            let red = rgb(0xe0474f);
            let (glow, blur, spread) = match (is_open, is_under) {
                (true, _) => (0.5, 8., 2.),
                (false, true) => (0.45, 6., 1.),
                (false, false) => (0.4, 5., 1.),
            };
            let glow = gpui::Hsla::from(red).opacity(glow);
            let shadow = falls(colours.shadow, 0., blur);
            mark.bg(rgb(0xffffff))
                .shadow(vec![BoxShadow { color: glow, spread_radius: px(spread), ..shadow }])
                .child(div().size_full().rounded(px(4.)).bg(pattern_slash(red, STRIPE, STRIPE)))
        }
        // Candy corn.
        Theme::Halloween => mark
            .flex()
            .flex_col()
            .child(div().h(px(0.3 * height)).rounded_t(px(4.)).bg(colour(colours.fg)))
            .child(div().h(px(0.34 * height)).bg(colour(colours.unread)))
            .child(div().flex_1().rounded_b(px(4.)).bg(colour(colours.accent))),
        _ => mark.bg(colour(colours.unread)),
    };
    div()
        .absolute()
        .left(px(-4.))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .opacity(shown)
        .child(mark)
}

impl Render for Rail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = div().id("inside").flex().flex_col().child(self.bird(window, cx));
        scrolls("rail", &self.scroll, Bar::Hidden, all, window, cx)
            .role(Role::Navigation)
            .aria_label(cx.t("app.sidebar.guilds"))
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .bg(colour(cx.side_colours().bg_rail))
    }
}
