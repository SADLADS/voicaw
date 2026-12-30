//! What saves it.

use std::fmt::Display;

use gpui::{AnyElement, ClickEvent, Context, Role, Window, div, prelude::*, px};

use super::{Film, circle};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::downloads::{self, Status};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{icon, tip, under_pointer};

#[derive(Clone, Copy, PartialEq)]
pub enum Where {
    /// Over its picture, before it's played.
    Corner,
    /// Among the controls.
    Row,
    /// Beside Retry.
    Beside,
}

impl Film {
    pub fn save_button(
        &self,
        place: Where,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let of = self.saves.clone()?;
        let coming = match self.saving {
            Some(Status::Coming(at)) => Some(at),
            _ => None,
        };
        let has_failed = self.saving == Some(Status::Failed);
        let name: [(&str, &dyn Display); 1] = [("name", &self.name)];
        let says = match coming {
            Some(_) => cx.t_with("media.video.downloading", &name),
            None => cx.t_with("media.video.download", &name),
        };
        let hint = match coming {
            Some(_) => cx.t("media.video.downloadingTitle"),
            None if has_failed => cx.t("media.video.downloadFailedRetry"),
            None => says.clone(),
        };
        let focus = own_focus("save".into(), window, cx).tab_stop(true);
        let mark = if has_failed { icon::TRIANGLE_EXCLAMATION } else { icon::DOWNLOAD };
        let mark = match coming {
            Some(at) => circle(16., 3., 0., at).into_any_element(),
            None => icon(mark)
                .size(px(if place == Where::Beside { 13. } else { 15. }))
                .text_color(gpui::white())
                .into_any_element(),
        };
        let name = self.name.clone();
        let button = div()
            .id("save")
            .named("save-video")
            .role(Role::Button)
            .aria_label(says)
            .track_focus(&focus)
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.))
            .rounded(px(6.))
            .cursor_pointer()
            .tooltip(tip(hint))
            .child(under_pointer())
            .on_click(move |_: &ClickEvent, _, cx| {
                cx.stop_propagation();
                downloads::save(&of, &name, cx);
            })
            .child(mark)
            .children(ring(&focus, 6., 0., window, cx));
        Some(match place {
            Where::Corner => button
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .w(px(32.))
                .bg(gpui::black().opacity(0.6))
                .opacity(0.9)
                .group_hover("video", |it| it.opacity(1.))
                .into_any_element(),
            Where::Row => button
                .relative()
                .w(px(32.))
                .opacity(0.9)
                .hover(|it| it.opacity(1.).bg(gpui::white().opacity(0.15)))
                .into_any_element(),
            Where::Beside => button
                .relative()
                .px(px(12.))
                .bg(gpui::white().opacity(0.15))
                .hover(|it| it.bg(gpui::white().opacity(0.25)))
                .into_any_element(),
        })
    }
}
