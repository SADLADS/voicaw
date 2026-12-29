//! What a message answers, over it: whose that is and how it starts, on one line (`.reply-snippet`).

use gpui::{
    App, Bounds, FontWeight, PathBuilder, Pixels, Role, SharedString, Stateful, canvas, div, point,
    prelude::*, px, svg,
};
use voicaw_client::chat::{Body, Parent, brief};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::clock::now;
use crate::known::Known;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, text};

const PICTURE: Pixels = px(17.);
/// The bend of the line that goes from it to the message's own picture.
const BEND: Pixels = px(6.);

pub struct Answered {
    name: SharedString,
    says: SharedString,
    /// It's a poll's end.
    is_result: bool,
}

/// As it's called and reads now.
pub fn answered(parent: &Parent, known: &dyn Known, cx: &App) -> Answered {
    let name = parent.by.and_then(|by| known.person(&by.to_string()));
    let name = name.or_else(|| parent.by_name.as_deref().map(str::to_owned));
    let is_result = parent.system.as_deref() == Some("poll_end");
    let says = match &parent.body {
        _ if is_result => cx.t("chat.pollEnd.replyPreview"),
        Some(Body::Text(says)) => brief(says, known, &cx.dates(), cx.language(), now()).into(),
        Some(Body::Unreadable) => cx.t("groups.messages.unreadable"),
        // It's gone, or isn't from who it's said to be.
        _ => "…".into(),
    };
    Answered { name: name.unwrap_or_default().into(), says, is_result }
}

impl Answered {
    pub fn copied(&self) -> String {
        let name = if self.name.is_empty() { "" } else { "\n" };
        format!("{}{name}{}\n", self.name, self.says)
    }
}

pub fn snippet(
    parent: &Parent,
    known: &dyn Known,
    is_compact: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let colours = cx.colours();
    let Answered { name, says, is_result } = answered(parent, known, cx);
    let (line, width, picture_at) =
        if is_compact { (px(40.), px(28.), px(72.)) } else { (px(31.), px(42.), px(78.)) };
    let id = parent.by.map(|by| by.to_string());
    let shade = id.as_ref().and_then(|id| known.shade(id)).unwrap_or(colours.fg_muted);
    let picture = parent.by.zip(id).map(|(by, id)| {
        let username = known.username(&id).unwrap_or_else(|| name.to_string());
        avatar(by, username, known.picture(&id), PICTURE)
    });
    let muted = colour(colours.fg_muted);
    div()
        .id("answered")
        .named("answered")
        .role(Role::Button)
        .aria_label(format!("{name}: {says}"))
        .relative()
        .flex()
        .overflow_hidden()
        .cursor_pointer()
        .pl(picture_at + px(if is_compact { 24. } else { 22. }))
        .pr(px(22.))
        .text_size(px(16.))
        .line_height(px(24.))
        .text_color(muted)
        .child(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, (), window, _| {
                    // In the middle of a line two wide.
                    let bounds = bounds.inset(px(1.));
                    let mut path = PathBuilder::stroke(px(2.));
                    path.move_to(point(bounds.left(), bounds.bottom() + px(1.)));
                    path.line_to(point(bounds.left(), bounds.top() + BEND));
                    path.curve_to(point(bounds.left() + BEND, bounds.top()), bounds.origin);
                    path.line_to(point(bounds.right() + px(1.), bounds.top()));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, muted);
                    }
                },
            )
            .absolute()
            .left(line)
            .top(px(11.))
            .w(width)
            .h(px(12.)),
        )
        .child(div().absolute().left(picture_at).top(px(5.)).children(picture))
        .child(
            div()
                // As today's: a pixel higher than half of what's left of the line.
                .relative()
                .top(px(-1.))
                .flex_shrink_0()
                .max_w(gpui::relative(0.6))
                .mr(px(6.))
                .truncate()
                .font_weight(FontWeight::BOLD)
                .text_color(colour(shade))
                .child(text(name)),
        )
        .when(is_result, |it| {
            let sign = svg().path(icon::SQUARE_POLL_HORIZONTAL).size(px(16.)).mt(px(4.));
            it.child(sign.mr(px(6.)).flex_shrink_0().text_color(colour(colours.accent_text)))
        })
        .child(div().relative().top(px(-1.)).flex_1().min_w_0().truncate().child(text(says)))
}
