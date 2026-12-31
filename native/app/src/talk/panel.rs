//! A list of messages under the header (`.pins-panel` in `dms.css`): what's pinned, or what was found.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight,
    MouseDownEvent, Pixels, Role, ScrollHandle, SharedString, Stateful, Subscription, Window,
    anchored, canvas, deferred, div, point, prelude::*, px, relative,
};
use voicaw_client::chat::Message;
use voicaw_client::dates::Moment;

use super::around::Between;
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::frame::Frame;
use crate::known::Author;
use crate::look::Looks;
use crate::message_text::Pressed;
use crate::messages::{MessageAlone, Told};
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::title_bar;
use crate::ui::{TEXT, colour, falls, icon, placed, text, tip, trouble};

const WIDTH: f32 = 420.;
const HEIGHT: f32 = 640.;
const MARGIN: f32 = 8.;
const PICTURE: f32 = 24.;
/// How much is shown of a long one.
const LONGEST: f32 = 240.;

/// What closes it.
pub type Close = Rc<dyn Fn(&mut Window, &mut App)>;

pub type Place = Rc<Cell<Bounds<Pixels>>>;

fn is_covered(window: &Window, cx: &App) -> bool {
    let frame = window.root::<Frame>().flatten();
    frame.is_some_and(|frame| frame.read(cx).has_dialog())
}

/// Escape, wherever the keyboard is, unless something else is closed by it.
pub fn on_escape<V: 'static>(
    close: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Subscription {
    cx.observe_keystrokes(move |this, event, window, cx| {
        if event.keystroke.key == "escape" && !is_covered(window, cx) {
            close(this, window, cx);
        }
    })
}

/// Closes it on a press anywhere but here and on `opener`. Not in a dialog over it.
fn closes(at: &Place, opener: &Place, close: Close) -> impl IntoElement + use<> {
    let (at, opener) = (at.clone(), opener.clone());
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |press: &MouseDownEvent, phase, window, cx| {
                let is_inside = [&at, &opener].iter().any(|it| it.get().contains(&press.position));
                if phase.capture() && !is_inside && !is_covered(window, cx) {
                    close(window, cx);
                }
            });
        },
    )
}

/// The panel, with `head` over what's in it. `at`: where it is. `opener`: what it's under, at its right end.
pub fn panel(
    (id, label): (&'static str, SharedString),
    (at, opener): (&Place, &Place),
    (head, inside): (AnyElement, Vec<AnyElement>),
    scroll: &ScrollHandle,
    close: Close,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let colours = cx.colours();
    let screen = window.viewport_size();
    let list = div().id("list").role(Role::List).p(px(8.)).flex().flex_col().children(inside);
    let list = scrolls("messages", scroll, Bar::Page, list, window, cx);
    let panel = div()
        .id(id)
        .named(id)
        .role(Role::Dialog)
        .aria_label(label)
        .occlude()
        .w(px(WIDTH).min(screen.width - px(2. * MARGIN)))
        .max_h(((screen.height - px(title_bar::HEIGHT)) * 0.7).min(px(HEIGHT)))
        .flex()
        .flex_col()
        .border_1()
        .border_color(colour(colours.border_dark))
        .rounded(px(8.))
        .bg(colour(colours.bg_elevated))
        .shadow(vec![falls(colours.shadow, 8., 24.)])
        .text_color(colour(colours.fg))
        .text_size(px(TEXT))
        .line_height(relative(1.5))
        .font_weight(FontWeight::NORMAL)
        .child(placed(at))
        .child(head)
        .child(list)
        .child(closes(at, opener, close));
    let over = anchored()
        .attach(opener.get(), Anchor::BottomRight)
        .anchor(Anchor::TopRight)
        .offset(point(px(0.), px(MARGIN)))
        .snap_to_window_with_margin(px(MARGIN));
    deferred(over.child(panel)).with_priority(1)
}

/// The row on top of a panel, over a line.
pub fn head(cx: &App) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(10.))
        .border_b_1()
        .border_color(colour(cx.colours().border_dark))
}

/// What the panel's called, in its head.
pub fn title(words: SharedString) -> Div {
    div()
        .flex_1()
        .text_size(px(16.))
        .line_height(relative(1.2))
        .font_weight(FontWeight::MEDIUM)
        .child(text(words))
}

/// There are none, and `how` there would be.
pub fn nothing(id: &'static str, words: SharedString, how: SharedString, cx: &App) -> Div {
    div()
        .named(id)
        .px(px(12.))
        .py(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .child(div().mb(px(4.)).child(text(words)))
        .child(
            div()
                .mb(px(4.))
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(colour(cx.colours().fg_muted))
                .child(text(how)),
        )
}

/// Why it can't be shown.
pub fn failed(why: &SharedString, cx: &App) -> Stateful<Div> {
    trouble(why.clone(), cx).m(px(8.)).text_color(colour(cx.colours().fg_muted))
}

/// A message, and what's drawn of it.
pub type Alone = (Arc<Message>, Entity<MessageAlone>);

/// What's pressed in it is told of by `V`.
pub fn alone<V: EventEmitter<Told>>(
    message: Arc<Message>,
    known: &Rc<Between>,
    cx: &mut Context<V>,
) -> Alone {
    let known = known.clone() as Rc<_>;
    let said = cx.new(|cx| MessageAlone::new(&message, &known, cx));
    let of = message.clone();
    cx.subscribe(&said, move |_, _, Pressed(target), cx| {
        cx.emit(Told::Pressed(of.clone(), target.clone()));
    })
    .detach();
    (message, said)
}

/// Something said in it instead of messages.
pub fn note(words: SharedString, cx: &App) -> Div {
    div().m(px(8.)).text_color(colour(cx.colours().fg_muted)).child(text(words))
}

/// A small button of a message's or over the list.
pub fn small_button(
    id: &'static str,
    label: SharedString,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .track_focus(&focus)
        .relative()
        .flex_none()
        .px(px(8.))
        .py(px(1.))
        .border_1()
        .rounded(px(8.))
        .text_size(px(12.8))
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(19.2))
        .cursor_pointer()
        .on_click(press)
        .child(text(label))
        .children(ring(&focus, 8., 1., window, cx))
}

/// A × of the panel's.
pub fn small(
    id: &'static str,
    label: SharedString,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    sign_button((id, icon::XMARK), (label.clone(), Some(label)), 28., press, window, cx)
}

/// One that's only a sign. `says`: under the pointer.
pub fn sign_button(
    (id, path): (&'static str, &'static str),
    (label, says): (SharedString, Option<SharedString>),
    side: f32,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    let (front, under) = (colour(colours.fg_muted), colour(colours.fg));
    let behind = colour(colours.bg_hover);
    let sign = icon(path).size(px(TEXT * icon::wide(path))).text_color(front);
    div()
        .id(id)
        .group(id)
        .role(Role::Button)
        .aria_label(label)
        .when_some(says, |it, says| it.tooltip(tip(says)))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(side))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |it| it.bg(behind))
        .on_click(press)
        .child(sign.group_hover(id, move |it| it.text_color(under)))
        .children(ring(&focus, 4., 0., window, cx))
}

/// To the message in its chat.
pub fn jump(
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let behind = colour(colours.bg_hover);
    small_button("jump", cx.t("chat.pins.jump"), press, window, cx)
        .text_color(colour(colours.fg))
        .bg(colour(colours.bg_elevated))
        .border_color(colour(colours.border_light))
        .hover(move |it| it.bg(behind))
}

/// `above`, whose message it is and when it was sent, `actions`, and what it says.
pub fn message(
    message: &Arc<Message>,
    said: &Entity<MessageAlone>,
    (above, actions): (Option<AnyElement>, impl IntoElement),
    known: &Between,
    cx: &App,
) -> Stateful<Div> {
    let (colours, dates) = (cx.colours(), cx.dates());
    let author = Author::of(message, known);
    let name = div()
        .min_w_0()
        .font_weight(FontWeight::BOLD)
        .when_some(author.shade, |it, shade| it.text_color(colour(shade)))
        .child(text(author.name.clone().unwrap_or_default()));
    let at = Moment::here(message.at * 1000);
    let exactly = format!("{}, {}", dates.date(at), dates.time_with_seconds(at));
    let when = div()
        .id("at")
        .flex_none()
        .ml(px(5.))
        .text_size(px(11.))
        .line_height(px(16.5))
        .text_color(colour(colours.fg_muted))
        .tooltip(tip(exactly))
        .child(text(format!("{}, {}", dates.date(at), dates.time(at))));
    let id = message.id.stored().unwrap_or_default();
    let actions = div()
        .ml_auto()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .opacity(0.6)
        .group_hover("message", |it| it.opacity(1.))
        .child(actions);
    let about = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .mb(px(4.))
        .child(author.face(px(PICTURE)))
        .child(name)
        .child(when)
        .child(actions);
    div()
        .id(("message", id as u64))
        .named_as(|| format!("message {id}"))
        .group("message")
        .role(Role::ListItem)
        .flex_none()
        .mb(px(8.))
        .px(px(10.))
        .py(px(8.))
        .border_1()
        .border_color(colour(colours.border_dark))
        .rounded(px(6.))
        .bg(colour(colours.bg_subtle))
        .children(above)
        .child(about)
        .child(div().max_h(px(LONGEST)).overflow_hidden().child(said.clone()))
}
