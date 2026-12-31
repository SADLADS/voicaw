//! A row of names over a page that's one of several (`.settings-tabs`).

use gpui::{App, Div, FontWeight, Role, SharedString, Window, div, prelude::*, px};

use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, text};

/// `all`: each with its name for the driver. `open`: which of them is.
pub fn tabs(
    all: Vec<(&'static str, SharedString)>,
    open: usize,
    choose: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let tab = |(at, (id, label)): (usize, (&'static str, SharedString))| {
        let is_open = at == open;
        let focus = own_focus(id.into(), window, cx).tab_stop(true);
        let colours = cx.colours();
        let (front, accent) = (colour(colours.fg), colour(colours.accent));
        let choose = choose.clone();
        div()
            .id(id)
            .named(id)
            .role(Role::Tab)
            .aria_label(label.clone())
            .aria_selected(is_open)
            .track_focus(&focus)
            .relative()
            .px(px(12.))
            .py(px(6.))
            .border_b_2()
            .border_color(if is_open { accent } else { gpui::transparent_black() })
            .text_color(if is_open { front } else { colour(colours.fg_muted) })
            .hover(|it| it.text_color(front))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .on_click(move |_, window, cx| choose(at, window, cx))
            .child(text(label))
            .children(ring(&focus, 0., 0., window, cx))
    };
    let tabs: Vec<_> = all.into_iter().enumerate().map(tab).collect();
    let row = div().id("tabs").role(Role::TabList).flex().gap(px(4.)).children(tabs);
    let line = colour(cx.colours().border_dark);
    div().mt(px(4.)).mb(px(12.)).border_b_1().border_color(line).child(row)
}
