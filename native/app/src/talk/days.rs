//! The calendar that `before:` and `after:` open under the search box (`SearchDatePicker.jsx`).

use std::rc::Rc;

use gpui::{
    App, Div, FontWeight, MouseButton, Role, SharedString, Stateful, Window, div, prelude::*, px,
};
use jiff::{ToSpan, civil::Date};
use voicaw_client::dates::Moment;
use voicaw_client::dates::typed::weeks_of;
use voicaw_client::theme::RADIUS_MD;

use crate::assets::icon;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, icon, text, tip};
use crate::when::today;

const DAY: f32 = 32.;
const GAP: f32 = 2.;

pub type Picks = Rc<dyn Fn(Date, &mut Window, &mut App)>;

/// The keyboard stays where it is, whatever's pressed.
fn stays(it: Stateful<Div>) -> Stateful<Div> {
    it.cursor_pointer().on_mouse_down(MouseButton::Left, |_, window, cx| {
        window.prevent_default();
        cx.stop_propagation();
    })
}

fn turn(
    (id, path): (&'static str, &'static str),
    label: SharedString,
    to: Date,
    moves: &Picks,
    cx: &App,
) -> impl IntoElement + use<> {
    let colours = cx.colours();
    let (behind, under) = (colour(colours.bg_hover), colour(colours.fg));
    let sign = icon(path).size(px(16.)).text_color(colour(colours.fg_muted));
    let moves = moves.clone();
    stays(div().id(id))
        .group(id)
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_MD))
        .hover(move |it| it.bg(behind))
        .on_click(move |_, window, cx| moves(to, window, cx))
        .child(sign.group_hover(id, move |it| it.text_color(under)))
        .named(id)
}

/// The month of `at`, the day that's marked. `moves` to another day, or `picks` one.
pub fn days(title: SharedString, at: Date, moves: &Picks, picks: &Picks, cx: &App) -> Div {
    let (colours, dates) = (cx.colours(), cx.dates());
    let (muted, today) = (colour(colours.fg_muted), today());
    let month = dates.month_and_year(Moment::on(at));
    let head = div()
        .flex()
        .items_center()
        .gap(px(4.))
        .mb(px(6.))
        .child(div().flex_1().text_size(px(11.)).text_color(muted).child(text(title)))
        .child(turn(
            ("month-before", icon::CHEVRON_LEFT),
            cx.t("events.calendar.previous"),
            at.saturating_sub(1.month()),
            moves,
            cx,
        ))
        .child(
            div()
                .min_w(px(97.5))
                .text_center()
                .text_size(px(13.))
                .font_weight(FontWeight::BLACK)
                .child(text(month.clone())),
        )
        .child(turn(
            ("month-after", icon::CHEVRON_RIGHT),
            cx.t("events.calendar.next"),
            at.saturating_add(1.month()),
            moves,
            cx,
        ));
    // Weeks start on Monday here, as in the calendar of events.
    let all = weeks_of(at, false);
    let names = all[..7].iter().enumerate().map(|(index, day)| {
        div()
            .id(("weekday", index))
            .flex_1()
            .flex()
            .justify_center()
            .py(px(2.))
            .text_size(px(11.))
            .text_color(muted)
            .tooltip(tip(dates.weekday(Moment::on(*day))))
            .child(text(dates.short_weekday(Moment::on(*day))))
    });
    let weeks = all.chunks(7).enumerate().map(|(week, days)| {
        let days = days.iter().enumerate().map(|(index, day)| {
            let day = *day;
            let (is_marked, is_other) = (day == at, day.month() != at.month());
            let edge =
                if day == today { colour(colours.accent) } else { gpui::transparent_black() };
            let lit = colour(colours.bg_hover);
            let picks = picks.clone();
            div()
                .id(("day", week * 7 + index))
                .role(Role::GridCell)
                .aria_label(dates.long_date(Moment::on(day)))
                .aria_selected(is_marked)
                .flex_1()
                .h(px(DAY))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(edge)
                .rounded(px(RADIUS_MD))
                .text_size(px(13.))
                .font_weight(FontWeight::NORMAL)
                .cursor_pointer()
                .when(is_other, |it| it.text_color(muted))
                .map(|it| match is_marked {
                    true => it.bg(colour(colours.accent)).text_color(colour(colours.on_accent)),
                    false => it.hover(move |it| it.bg(lit)),
                })
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    picks(day, window, cx);
                })
                .child(text(day.day().to_string()))
                .named_as(|| format!("day {day}"))
        });
        div().flex().gap(px(GAP)).children(days.collect::<Vec<_>>())
    });
    let grid = div()
        .id("days")
        .role(Role::Grid)
        .aria_label(month)
        .flex()
        .flex_col()
        .gap(px(GAP))
        .child(div().flex().gap(px(GAP)).children(names.collect::<Vec<_>>()))
        .children(weeks.collect::<Vec<_>>());
    div().p(px(4.)).child(head).child(grid)
}
