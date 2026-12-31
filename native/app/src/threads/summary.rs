//! Under a message that a thread was started from: what it's called, how much is in it, and when something last was
//! (`ThreadSummary.jsx`).

use gpui::{App, ClickEvent, Div, FontWeight, Role, Window, div, prelude::*, px};
use voicaw_client::dates::Moment;
use voicaw_client::guilds::Thread;

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, icon, text};

const SIZE: f32 = 13.;

/// When something was last said in it, or it was started.
pub(super) fn last(thread: &Thread, cx: &App) -> String {
    let at = thread.last_activity.or(thread.created_at).unwrap_or_default();
    cx.dates().date_and_time(Moment::here(at * 1000))
}

pub fn summary(
    thread: &Thread,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let colours = cx.colours();
    let focus = own_focus("thread".into(), window, cx).tab_stop(true);
    let count = match thread.message_count {
        0 => cx.t("guilds.threads.summary.noMessages"),
        count => cx.t_count("guilds.threads.summary.messages", count, &[]),
    };
    let when = match thread.archived {
        true => cx.t("guilds.threads.archived"),
        false => last(thread, cx).into(),
    };
    let label = format!("{}, {count}, {when}", thread.name);
    let sign = icon(icon::COMMENTS).size(px(SIZE * icon::wide(icon::COMMENTS)));
    let sign = sign.text_color(colour(colours.fg_muted));
    // As wide as every icon's box.
    let sign = div().flex_none().w(px(SIZE * 1.25)).flex().justify_center().child(sign);
    let (edge, behind) = (colour(colours.border_light), colour(colours.bg_hover));
    let (id, name) = (thread.id, thread.name.clone());
    let it = div()
        .id("thread")
        .named_as(|| format!("summary {id}"))
        .role(Role::Button)
        .aria_label(label)
        .track_focus(&focus)
        .relative()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(10.))
        .py(px(6.))
        .border_1()
        .border_color(colour(colours.border_dark))
        .rounded(px(6.))
        .bg(colour(colours.bg_subtle))
        .text_size(px(SIZE))
        .line_height(px(SIZE * 1.5))
        .text_color(colour(colours.fg_muted))
        .cursor_pointer()
        .hover(move |it| it.border_color(edge).bg(behind))
        .on_click(press)
        .child(sign)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(colour(colours.fg))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text(name)),
        )
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_color(colour(colours.link))
                .child(text(count)),
        )
        .child(div().flex_none().whitespace_nowrap().child(text(when)))
        .children(ring(&focus, 6., 1., window, cx));
    // No wider than what it says.
    div().flex().child(it)
}
