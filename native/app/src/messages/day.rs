//! The line where a new day starts, with its date in the middle, and what it's made of at Christmas and Halloween.

use gpui::{
    AnyElement, App, Bounds, ContentMask, Div, FontWeight, Hsla, Path, PathBuilder, Pixels, Point,
    Window, canvas, div, fill, img, point, prelude::*, px, size,
};
use voicaw_client::dates::Moment;
use voicaw_client::theme::Theme;

use crate::assets::icon;
use crate::look::Looks;
use crate::ui::{colour, text};

/// `at`: a moment of that day, in milliseconds.
pub fn day_line(at: i64, cx: &App) -> Div {
    let (theme, colours) = (cx.theme(), cx.colours());
    let date = text(cx.dates().long_date(Moment::here(at)));
    let is_halloween = theme == Theme::Halloween;
    let shade = if is_halloween { colours.unread } else { colours.fg_muted };
    let line = div()
        .flex()
        .gap(px(8.))
        .mt(px(16.))
        .mb(px(8.))
        .mx(px(20.))
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(shade));
    // Before the date and after it.
    let halves = [0, 1].map(|half| match theme {
        Theme::Christmas => garland().into_any_element(),
        Theme::Halloween => drips(half, colour(colours.unread)).into_any_element(),
        _ => {
            div().flex_1().mt(px(1.)).h(px(1.)).bg(colour(colours.border_light)).into_any_element()
        }
    });
    let [before, after] = halves;
    let is_plain = !matches!(theme, Theme::Christmas | Theme::Halloween);
    let date = div().when(theme == Theme::Christmas, |it| it.line_height(px(20.))).child(date);
    line.when(is_plain, |it| it.items_center())
        .when(!is_plain, |it| it.items_start())
        .child(before)
        .child(date)
        .child(after)
}

/// Lights on a wire, as many whole pieces as fit, stretched to end where the line does.
fn garland() -> impl IntoElement {
    const PIECE: f32 = 176.;
    canvas(
        |bounds: Bounds<Pixels>, window, cx| {
            let pieces = (bounds.size.width / px(PIECE)).round().max(1.);
            let piece = size(bounds.size.width / pieces, bounds.size.height);
            let mut all: Vec<AnyElement> = Vec::new();
            let mut left = bounds.left();
            while left < bounds.right() - px(1.) {
                let mut one = img(icon::GARLAND)
                    .w(piece.width)
                    .h(piece.height)
                    // Or it keeps its own.
                    .aspect_ratio(piece.width / piece.height)
                    .object_fit(gpui::ObjectFit::Fill)
                    .into_any_element();
                one.prepaint_as_root(point(left, bounds.top()), piece.into(), window, cx);
                all.push(one);
                left += piece.width;
            }
            all
        },
        |_, mut all, window, cx| all.iter_mut().for_each(|one| one.paint(window, cx)),
    )
    .flex_1()
    .h(px(30.))
}

/// How far along each half they hang, and how low.
const DRIPS: [[(f32, f32); 3]; 2] =
    [[(0.18, 8.), (0.52, 12.), (0.84, 6.)], [(0.14, 10.), (0.47, 6.), (0.80, 11.)]];

fn drips(half: usize, shade: Hsla) -> Div {
    let shade = shade.opacity(0.8);
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        // From under the line, which would show through them otherwise.
        let top = px(2.);
        let line = Bounds { size: size(bounds.size.width, top), ..bounds };
        window.paint_quad(fill(line, shade));
        let under = Bounds::from_corners(bounds.origin + point(px(0.), top), bounds.bottom_right());
        window.with_content_mask(Some(ContentMask { bounds: under }), |window| {
            for (along, low) in DRIPS[half] {
                let left = (bounds.size.width - px(9.)) * along;
                let drip = drip(bounds.origin + point(left, px(1.)), low);
                if let Some(drip) = drip {
                    window.paint_path(drip, shade);
                }
            }
        });
    };
    div().flex_1().mt(px(7.)).h(px(15.)).child(canvas(|_, _, _| (), paint).size_full())
}

/// `halloween-drip.svg`, stretched to be so low.
fn drip(from: Point<Pixels>, low: f32) -> Option<Path> {
    let at = |x: f32, y: f32| from + point(px(x), px(y * low / 14.));
    let mut drip = PathBuilder::fill();
    drip.move_to(at(0., 0.));
    drip.cubic_bezier_to(at(3.2, 12.), at(3.2, 0.), at(3., 7.));
    drip.curve_to(at(5.8, 12.), at(4.5, 15.));
    drip.cubic_bezier_to(at(9., 0.), at(6., 7.), at(5.8, 0.));
    drip.close();
    drip.build().ok()
}
