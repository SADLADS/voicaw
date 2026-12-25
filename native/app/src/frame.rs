//! All that's in the window: its title bar, the page under it, and its edges, which make it bigger and smaller.

use gpui::{
    AnyElement, AnyView, Context, CursorStyle, Decorations, Entity, MouseButton, Render,
    ResizeEdge, Window, div, prelude::*, px,
};
use voicaw_client::theme::TEXT_BODY;

use crate::assets::FONT;
use crate::look::{self, Looks};
use crate::title_bar::TitleBar;
use crate::ui::colour;

/// How near an edge the pointer has to be.
const EDGE: f32 = 5.;
/// How far a corner goes along its edges.
const CORNER: f32 = 14.;

pub struct Frame {
    bar: Entity<TitleBar>,
    page: AnyView,
}

impl Frame {
    pub fn new(page: AnyView, window: &mut Window, cx: &mut Context<Self>) -> Self {
        window.observe_window_appearance(|_, cx| look::follow_system(cx)).detach();
        cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                look::check_season(cx);
            }
        })
        .detach();
        Self { bar: cx.new(|cx| TitleBar::new(window, cx)), page }
    }

    pub fn bar(&self) -> &Entity<TitleBar> {
        &self.bar
    }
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
            .text_size(px(TEXT_BODY))
            .child(self.bar.clone())
            .child(div().flex_1().min_h_0().w_full().child(self.page.clone()))
            .children(edges(window))
    }
}
