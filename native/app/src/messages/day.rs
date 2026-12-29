//! The line where a new day starts, with its date in the middle, and what it's made of at Christmas and Halloween; and
//! the one where what's new does.

use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Div, FontWeight, Hsla, Path, PathBuilder,
    Pixels, Point, Role, Stateful, Window, canvas, div, fill, img, linear_color_stop,
    linear_gradient, outline, point, prelude::*, px, rgb, size,
};
use unicode_segmentation::UnicodeSegmentation;
use voicaw_client::dates::Moment;
use voicaw_client::theme::Theme;

use crate::assets::icon;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, text};

pub const LINE_ABOVE: Pixels = px(16.);
pub const LINE_BELOW: f32 = 8.;

/// `at`: a moment of that day, in milliseconds.
pub fn day_line(at: i64, cx: &App) -> Div {
    let (theme, colours) = (cx.theme(), cx.colours());
    let date = text(cx.dates().long_date(Moment::here(at)));
    let is_halloween = theme == Theme::Halloween;
    let shade = if is_halloween { colours.unread } else { colours.fg_muted };
    let line = div()
        .flex()
        .gap(px(8.))
        .mt(LINE_ABOVE)
        .mb(px(LINE_BELOW))
        .mx(px(20.))
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(shade));
    // Before the date and after it.
    let halves = [0, 1].map(|half| match theme {
        Theme::Christmas => garland().into_any_element(),
        Theme::Halloween => {
            drips(&DRIPS[half], colour(colours.unread)).flex_1().mt(px(7.)).into_any_element()
        }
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

/// `day`: a moment of the day that starts there too.
pub fn new_line(day: Option<i64>, cx: &App) -> Stateful<Div> {
    let (theme, colours) = (cx.theme(), cx.colours());
    let (danger, unread) = (colour(colours.danger), colour(colours.unread));
    let plain = |shade| div().flex_1().h(px(1.)).bg(shade).into_any_element();
    // Up to the date, and up to the sign.
    let (first, last, shade) = match theme {
        Theme::Christmas => {
            let halves = [(); 2].map(|()| garland().into_any_element());
            let [first, last] = halves;
            (first, last, colours.danger_text)
        }
        Theme::Halloween => {
            // What hangs from it takes no room.
            let hangs = drips(&NEW_DRIPS, unread).absolute().top_0().left_0().right_0();
            let last = div().relative().flex_1().h(px(2.)).child(hangs);
            (plain(unread), last.into_any_element(), colours.unread)
        }
        _ => (plain(danger), plain(danger), colours.danger_text),
    };
    div()
        .id("new")
        .named("new")
        .role(Role::Splitter)
        .aria_label(cx.t("chat.newDivider.label"))
        .flex()
        .map(|it| if theme == Theme::Christmas { it.items_start() } else { it.items_center() })
        .mt(LINE_ABOVE)
        .mb(px(LINE_BELOW))
        .mx(px(20.))
        .text_size(px(12.))
        .line_height(px(if theme == Theme::Christmas { 20. } else { 18. }))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(shade))
        .when_some(day, |it, day| {
            let date = cx.dates().long_date(Moment::here(day));
            it.child(first).child(div().px(px(8.)).child(text(date)))
        })
        .child(last)
        .child(new_sign(cx))
}

/// "New", at the end of its line.
fn new_sign(cx: &App) -> Div {
    let (theme, colours) = (cx.theme(), cx.colours());
    let says = cx.t("chat.newDivider.pill").to_uppercase();
    let sign = div()
        .relative()
        .flex_shrink_0()
        .text_size(px(10.))
        .font_weight(FontWeight::BOLD)
        .line_height(px(13.));
    match theme {
        Theme::Christmas => sign
            .pl(px(17.))
            .pr(px(7.))
            .line_height(px(20.))
            .text_color(gpui::white())
            .child(canvas(|_, _, _| (), gift_tag(colour(colours.bg_subtle))).absolute().inset_0())
            .child(spaced(&says, px(0.4))),
        Theme::Halloween => sign
            .ml(px(8.))
            .px(px(7.))
            .py(px(1.))
            .rounded(px(4.))
            .text_color(colour(colours.bg_rail))
            .bg(colour(colours.unread))
            .child(spaced(&says, px(0.6))),
        _ => {
            let behind = colour(colours.danger);
            let shape = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
                if let Some(shape) = pointed(bounds, px(6.)) {
                    window.paint_path(shape, behind);
                }
            };
            sign.py(px(1.))
                .pl(px(8.))
                .pr(px(6.))
                .text_color(colour(colours.on_accent))
                .child(canvas(|_, _, _| (), shape).absolute().inset_0())
                .child(div().relative().child(text(says)))
        }
    }
}

/// With that much after each letter.
fn spaced(says: &str, space: Pixels) -> Div {
    let letters = says.graphemes(true).map(|letter| div().pr(space).child(text(letter.to_owned())));
    div().relative().flex().children(letters)
}

/// Its left end is a point, so long; its right corners are round.
fn pointed(bounds: Bounds<Pixels>, long: Pixels) -> Option<Path> {
    const ROUND: Pixels = px(4.);
    let (left, right) = (bounds.left() + long, bounds.right());
    let (top, bottom) = (bounds.top(), bounds.bottom());
    let mut path = PathBuilder::fill();
    path.move_to(point(bounds.left(), bounds.center().y));
    path.line_to(point(left, top));
    path.line_to(point(right - ROUND, top));
    path.curve_to(point(right, top + ROUND), point(right, top));
    path.line_to(point(right, bottom - ROUND));
    path.curve_to(point(right - ROUND, bottom), point(right, bottom));
    path.line_to(point(left, bottom));
    path.close();
    path.build().ok()
}

/// On the end of the garland's wire, which goes through its hole (`christmas.css`, with its colours).
fn gift_tag(behind: Hsla) -> impl FnOnce(Bounds<Pixels>, (), &mut Window, &mut App) {
    move |bounds, (), window, _| {
        let (top, bottom) = (rgb(0xc9_3541), rgb(0xa4_2633));
        let shades =
            linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.));
        if let Some(shape) = pointed(bounds, px(9.)) {
            window.paint_path(shape, shades);
        }
        let hole = point(bounds.left() + px(10.5), bounds.center().y);
        let round = |radius: f32| {
            let radius = px(radius);
            let corner = hole - point(radius, radius);
            Bounds { origin: corner, size: size(radius * 2., radius * 2.) }
        };
        window.paint_quad(fill(round(2.9), behind).corner_radii(px(2.9)));
        let wire =
            Bounds { origin: point(bounds.left(), hole.y - px(0.75)), size: size(px(8.), px(1.5)) };
        window.paint_quad(fill(wire, rgb(0x3f_604b)));
        let ring = outline(round(3.6), rgb(0xf0_c14b), BorderStyle::Solid);
        window.paint_quad(ring.corner_radii(px(3.6)).border_widths(px(1.2)));
    }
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

/// From the line up to what's new.
const NEW_DRIPS: [(f32, f32); 5] = [(0.08, 8.), (0.27, 13.), (0.49, 6.), (0.68, 11.), (0.86, 7.)];

fn drips(from: &'static [(f32, f32)], shade: Hsla) -> Div {
    let shade = shade.opacity(0.8);
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        // From under the line, which would show through them otherwise.
        let top = px(2.);
        let line = Bounds { size: size(bounds.size.width, top), ..bounds };
        window.paint_quad(fill(line, shade));
        let under = Bounds::from_corners(bounds.origin + point(px(0.), top), bounds.bottom_right());
        window.with_content_mask(Some(ContentMask { bounds: under }), |window| {
            for &(along, low) in from {
                let left = (bounds.size.width - px(9.)) * along;
                let drip = drip(bounds.origin + point(left, px(1.)), low);
                if let Some(drip) = drip {
                    window.paint_path(drip, shade);
                }
            }
        });
    };
    div().h(px(15.)).child(canvas(|_, _, _| (), paint).size_full())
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
