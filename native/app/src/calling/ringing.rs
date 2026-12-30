//! Somebody's calling, over whatever page is open (`IncomingCall.jsx`). Answering goes to where the call is.

use gpui::{
    App, ClickEvent, Context, Div, Entity, FontWeight, Hsla, Render, Role, SharedString, Stateful,
    Window, div, prelude::*, px, relative,
};
use voicaw_client::calls::{Stage, With};

use super::controls::sign;
use super::face::{Face, face};
use super::{Calling, group_title, name_of, route_of};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::pages::go;
use crate::ui::{colour, falls, text, tip};

pub struct Ringing {
    home: Entity<Home>,
    calling: Entity<Calling>,
}

impl Ringing {
    pub fn new(home: Entity<Home>, calling: Entity<Calling>, cx: &mut Context<Self>) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&calling, |_, _, cx| cx.notify()).detach();
        Self { home, calling }
    }

    /// `under`: what's behind its sign, and under the pointer.
    fn button(
        (id, path): (&'static str, &'static str),
        says: SharedString,
        (behind, under): (Hsla, Hsla),
        is_disabled: bool,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        const SIDE: f32 = 44.;
        let focus = own_focus(id.into(), window, cx).tab_stop(!is_disabled);
        let front = colour(cx.colours().on_accent);
        div()
            .id(id)
            .named(id)
            .role(Role::Button)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(SIDE))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(behind)
            .map(|it| match is_disabled {
                true => it.opacity(0.5),
                false => it.cursor_pointer().hover(move |it| it.bg(under)).on_click(press),
            })
            .child(sign(path, 17.).text_color(front))
            .children(ring(&focus, SIDE / 2., 0., window, cx))
    }
}

impl Render for Ringing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let calls = self.calling.read(cx).calls().clone();
        let call = calls.now().filter(|call| !call.is_ours && call.stage != Stage::Active);
        let Some(call) = call else { return div().into_any_element() };
        let is_answered = call.stage == Stage::Connecting;
        let home = self.home.clone();
        let caller = name_of(&call.caller, home.read(cx));
        let (title, says) = match &call.with {
            With::Person(who) => (name_of(who, home.read(cx)), cx.t("calls.incoming.voiceCall")),
            With::Group { id, .. } => {
                let title = group_title(id, home.read(cx), cx);
                let title = title.unwrap_or_else(|| cx.t("calls.incoming.groupCall"));
                (title, cx.t_with("calls.incoming.startedCall", &[("name", &caller)]))
            }
        };
        let says = if is_answered { cx.t("calls.panel.connecting") } else { says };
        let how = Face { side: 44., ring: 2., is_speaking: !is_answered };
        let who = &call.caller;
        let face = home.update(cx, |home, cx| face(who.id, &who.name, how, home, window, cx));
        let colours = cx.colours();
        let declines = calls.clone();
        let decline = Self::button(
            ("decline", icon::PHONE_SLASH),
            cx.t("calls.incoming.decline"),
            (colour(colours.danger), colour(colours.danger_hover)),
            is_answered,
            move |_, _, _| declines.decline(),
            window,
            cx,
        );
        let to = route_of(&call.with);
        let accept = Self::button(
            ("accept", icon::PHONE),
            cx.t("calls.incoming.accept"),
            (colour(colours.success), colour(colours.success_hover)),
            is_answered,
            move |_, _, cx| {
                calls.answer();
                go(to.clone(), cx);
            },
            window,
            cx,
        );
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .line_height(relative(1.3))
            .child(div().truncate().font_weight(FontWeight::BOLD).child(text(title.clone())))
            .child(div().text_size(px(13.)).text_color(colour(colours.fg_muted)).child(text(says)));
        let card = div()
            .id("ringing")
            .named("ringing")
            .role(Role::AlertDialog)
            .aria_label(cx.t_with("calls.incoming.label", &[("name", &title)]))
            .occlude()
            .w(px(380.).min(window.viewport_size().width - px(24.)))
            .px(px(14.))
            .py(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(12.))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .shadow(vec![falls(colours.popup_shadow, 8., 30.)])
            .child(face)
            .child(words)
            .child(decline)
            .child(accept);
        let place = div().absolute().top(px(12.)).left_0().right_0().flex().justify_center();
        place.child(card).into_any_element()
    }
}
