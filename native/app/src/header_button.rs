//! A round button in the header of a chat (`.chat-call-button` in `voice.css`): its pinned messages, who's in it.

use gpui::{App, ClickEvent, Div, Hsla, Role, SharedString, Stateful, Window, div, prelude::*, px};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, icon, tip};

pub const SIDE: f32 = 34.;
const SIGN: f32 = 17.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Is {
    Off,
    /// What it's for is shown now.
    On,
    /// There's no use for it now.
    Disabled,
}

/// `label`: for who can't see it, and what it says under the pointer. `under`: its sign's colour there.
pub fn header_button(
    (id, path): (&'static str, &'static str),
    (label, says): (SharedString, SharedString),
    is: Is,
    under: Hsla,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let (is_on, is_disabled) = (is == Is::On, is == Is::Disabled);
    let focus = own_focus(id.into(), window, cx).tab_stop(!is_disabled);
    let front = colour(if is_on { colours.fg } else { colours.fg_muted });
    let behind = colour(colours.bg_hover);
    let sign = icon(path).size(px(SIGN * icon::wide(path))).text_color(front);
    div()
        .id(id)
        .named(id)
        .group(id)
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(is_on)
        .tooltip(tip(says))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(SIDE))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .map(|it| match is_disabled {
            true => it.opacity(0.4),
            false => it.hover(move |it| it.bg(behind)).cursor_pointer().on_click(press),
        })
        .child(sign.when(is == Is::Off, |it| it.group_hover(id, move |it| it.text_color(under))))
        .children(ring(&focus, SIDE / 2., 0., window, cx))
}
