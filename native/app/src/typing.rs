//! "Alice is typing…", over the bottom of a chat's messages, which leave room for it (`TypingIndicator.jsx`,
//! `utils/typing.js`).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, FontWeight, Hsla, Render, Role, Task,
    Window, div, linear_color_stop, linear_gradient, prelude::*, px, rgb,
};
use voicaw_client::server::News;
use voicaw_client::theme::Theme;

use crate::known::Known;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, ease, falls, with_bold};

/// They say so again every few seconds while they type.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(10);
const HEIGHT: f32 = 18.;

pub struct Typing {
    /// As the server calls the chat.
    chat: String,
    known: Rc<dyn Known>,
    /// In the order they began in, each until it's forgotten.
    who: Vec<(i64, Task<()>)>,
}

impl Typing {
    pub fn new(chat: String, known: Rc<dyn Known>) -> Self {
        Self { chat, known, who: Vec::new() }
    }

    pub fn told(&mut self, news: &News, cx: &mut Context<Self>) {
        let Some((chat, person)) = news.typing() else { return };
        if chat != self.chat || self.known.is_blocked(&person.to_string()) {
            return;
        }
        let forgets = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FORGOTTEN_AFTER).await;
            let _ = this.update(cx, |this: &mut Self, cx| this.stopped(person, cx));
        });
        match self.who.iter_mut().find(|(who, _)| *who == person) {
            Some((_, until)) => *until = forgets,
            None => {
                self.who.push((person, forgets));
                cx.notify();
            }
        }
    }

    /// Their message is here.
    pub fn stopped(&mut self, person: i64, cx: &mut Context<Self>) {
        let before = self.who.len();
        self.who.retain(|(who, _)| *who != person);
        if self.who.len() != before {
            cx.notify();
        }
    }

    fn said(&self, cx: &App) -> impl IntoElement {
        let name = |(who, _): &(i64, Task<()>)| {
            let name = self.known.person(&who.to_string());
            name.unwrap_or_else(|| cx.t("chat.reactions.someone").to_string())
        };
        let names: Vec<_> = self.who.iter().map(name).collect();
        let key = match names.len() {
            1 => "chat.typing.one",
            2 => "chat.typing.two",
            3 => "chat.typing.three",
            _ => "chat.typing.several",
        };
        let names = ["a", "b", "c"].into_iter().zip(&names);
        let names: Vec<(&str, &dyn std::fmt::Display)> =
            names.map(|(at, name)| (at, name as _)).collect();
        let said = cx.language().pieces(key, None, &names);
        with_bold(&said, FontWeight::SEMIBOLD, Some(colour(cx.colours().fg)))
    }
}

/// How far down one of the three is, how much of it's seen and how large it is, `time` of a round after the first began.
fn moved(theme: Theme, dot: usize, time: f32) -> (f32, f32, f32) {
    let between = |from: f32, to: f32, at: f32| from + (to - from) * at;
    if theme == Theme::Halloween {
        // They rise and pop.
        let at = (time - dot as f32 / 3.).rem_euclid(1.);
        let eased = |start: f32, end: f32| ease([0.42, 0., 1., 1.], (at - start) / (end - start));
        let seen = match at {
            _ if at < 0.25 => eased(0., 0.25),
            _ if at < 0.75 => 1.,
            _ => 1. - eased(0.75, 1.),
        };
        return if at < 0.75 {
            let on = eased(0., 0.75);
            (between(2., -5., on), seen, between(0.5, 1., on))
        } else {
            let on = eased(0.75, 1.);
            (between(-5., -7., on), seen, between(1., 1.5, on))
        };
    }
    let at = (time - dot as f32 * 0.125).rem_euclid(1.);
    let eased = |time: f32| ease([0.42, 0., 0.58, 1.], time);
    let on = match at {
        _ if at < 0.3 => eased(at / 0.3),
        _ if at < 0.6 => 1. - eased((at - 0.3) / 0.3),
        _ => 0.,
    };
    (-3. * on, between(0.35, 1., on), 1.)
}

/// One of them, at rest.
fn dot(theme: Theme, which: usize, cx: &App) -> Div {
    let dot = div().absolute().rounded_full();
    if theme != Theme::Christmas {
        let colours = cx.colours();
        let shade = if theme == Theme::Halloween { colours.online } else { colours.fg };
        return dot.bg(colour(shade));
    }
    // A light: red, gold and green.
    let bulb: Hsla = rgb([0x00ff_5a5f, 0x00ff_c94d, 0x0062_d88a][which]).into();
    let glow = |spread: f32, blur, seen| gpui::BoxShadow {
        color: bulb.opacity(seen),
        spread_radius: px(spread),
        ..falls(cx.colours().fg, 0., blur)
    };
    let shine = div().absolute().left(px(1.5)).top(px(1.5)).size(px(2.)).rounded_full();
    dot.bg(bulb)
        .shadow(vec![glow(1., 4., 0.6), glow(3., 10., 0.35)])
        .child(shine.bg(gpui::white().opacity(0.8)))
}

fn dots(theme: Theme, time: Option<f32>, cx: &App) -> Div {
    let (width, height, gap) = if theme == Theme::Christmas { (6., 8., 4.) } else { (5., 5., 3.) };
    // They're in the middle, but rise from the bottom of a room of their own.
    let top = if theme == Theme::Halloween { 7. } else { 0. };
    let room = if theme == Theme::Halloween { 12. } else { height };
    let dots = (0..3).map(|which| {
        let (up, seen, size) = time.map_or((0., 0.6, 1.), |time| moved(theme, which, time));
        let (wide, high) = (width * size, height * size);
        dot(theme, which, cx)
            .left(px((width + gap) * which as f32 + (width - wide) / 2.))
            .top(px(top + up + (height - high) / 2.))
            .w(px(wide))
            .h(px(high))
            .opacity(seen)
    });
    div().relative().flex_none().w(px(width * 3. + gap * 2.)).h(px(room)).children(dots)
}

impl Render for Typing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ground = colour(cx.colours().bg_subtle);
        // What scrolls under the box isn't cut off in a hard line.
        let fades = |from| {
            let (solid, gone) = (linear_color_stop(ground, from), ground.opacity(0.));
            linear_gradient(0., solid, linear_color_stop(gone, 1.))
        };
        let over = div().absolute().left_0().right(px(12.)).bottom_0();
        if self.who.is_empty() {
            return over.h(px(10.)).bg(fades(0.)).into_any_element();
        }
        let theme = cx.theme();
        let dots: AnyElement = if cx.reduce_motion() {
            dots(theme, None, cx).into_any_element()
        } else {
            let round = Animation::new(Duration::from_millis(1200)).repeat();
            div()
                .flex_none()
                .with_animation("typing", round, move |it, time| it.child(Moving(theme, time)))
                .into_any_element()
        };
        over.child(div().absolute().left_0().right_0().bottom_0().h(px(10.)).bg(fades(0.)))
            .child(
                div()
                    .id("typing")
                    .role(Role::Status)
                    .relative()
                    .h(px(HEIGHT))
                    .pl(px(16.))
                    .pr(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(12.5))
                    .line_height(px(HEIGHT))
                    .text_color(colour(cx.colours().fg_muted))
                    .bg(fades(0.4))
                    .child(dots)
                    .child(div().min_w_0().truncate().child(self.said(cx)))
                    .named("typing"),
            )
            .into_any_element()
    }
}

/// The dots at some time of their round.
#[derive(IntoElement)]
struct Moving(Theme, f32);

impl RenderOnce for Moving {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        dots(self.0, Some(self.1), cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_bounce_one_after_the_other() {
        let is_near = |(a, b, c): (f32, f32, f32), (d, e, f): (f32, f32, f32)| {
            [(a, d), (b, e), (c, f)].iter().all(|(one, other)| (one - other).abs() < 0.01)
        };
        assert!(is_near(moved(Theme::Dark, 0, 0.3), (-3., 1., 1.)));
        assert!(is_near(moved(Theme::Dark, 0, 0.8), (0., 0.35, 1.)));
        assert!(is_near(moved(Theme::Dark, 1, 0.425), (-3., 1., 1.)));
        assert!(is_near(moved(Theme::Halloween, 0, 0.), (2., 0., 0.5)));
        assert!(is_near(moved(Theme::Halloween, 0, 0.7499), (-5., 1., 1.)));
        assert!(is_near(moved(Theme::Halloween, 1, 0.3332), (-7., 0., 1.5)));
    }
}
