//! A voice message in a message (`VoiceMessage.jsx`): play and pause, how loud each part of it is, filled as it plays,
//! which is pressed or dragged on to go there, the time and the speed.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontFeatures, FontWeight, KeyDownEvent,
    Render, Role, SharedString, Stateful, Task, Window, div, prelude::*, px,
};
use voicaw_client::attachment::Address;

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::downloads;
use crate::look::Looks;
use crate::messages::spins;
use crate::named::Named;
use crate::track::{Comes, Track, along};
use crate::ui::{colour, icon, text, tip, under_pointer};

const BARS: usize = 40;
pub struct Voice {
    of: Arc<Address>,
    name: SharedString,
    bars: [f32; BARS],
    track: Entity<Track>,
    /// In the message box, before it's sent.
    is_in_box: bool,
    /// Draws it again when the next bar's reached, or the next second.
    next: Option<Task<()>>,
}

/// How loud each bar's part of it is, from 0 to 1. Without anything to go by they're all quiet.
fn bars(loud: Option<&[u8]>) -> [f32; BARS] {
    let Some(loud) = loud.filter(|loud| !loud.is_empty()) else { return [0.15; BARS] };
    std::array::from_fn(|bar| {
        let from = bar * loud.len() / BARS;
        let to = ((bar + 1) * loud.len() / BARS).max(from + 1);
        let part = &loud[from..to];
        part.iter().map(|it| f32::from(*it)).sum::<f32>() / part.len() as f32 / 255.
    })
}

/// "1:05", or "1:00:05".
pub fn clock(seconds: f64) -> String {
    let all = if seconds.is_finite() { seconds.max(0.) as u64 } else { 0 };
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

impl Voice {
    pub fn new(of: Arc<Address>, name: SharedString, cx: &mut Context<Self>) -> Self {
        let bars = bars(of.voice.iter().flatten().next().map(Vec::as_slice));
        let track = cx.new(|_| Track::new(Comes::Whole(of.clone()), of.length));
        cx.observe(&track, |_, _, cx| cx.notify()).detach();
        Self { of, name, bars, track, is_in_box: false, next: None }
    }

    /// As wide as there's room, and lower.
    pub fn in_the_box(mut self) -> Self {
        self.is_in_box = true;
        self
    }

    /// How many bars are filled.
    fn filled(&self, cx: &App) -> usize {
        let through = self.track.read(cx).through() * BARS as f64;
        (through + 0.5).floor().clamp(0., BARS as f64) as usize
    }

    /// Nothing's drawn until something looks different.
    fn wait(&mut self, cx: &mut Context<Self>) {
        let track = self.track.read(cx);
        let (at, length) = (track.at(), track.length());
        let second = at.floor() + 1. - at;
        let bar = (self.filled(cx) as f64 + 0.5) / BARS as f64 * length - at;
        let soonest = if bar > 0. { bar.min(second) } else { second };
        self.next = track.wait(soonest, cx);
    }

    fn play_says(&self, cx: &App) -> SharedString {
        cx.t(if self.track.read(cx).is_playing() {
            "media.voice.pause"
        } else {
            "media.voice.play"
        })
    }

    fn play_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let (is_playing, is_loading) = {
            let track = self.track.read(cx);
            (track.is_playing(), track.is_loading())
        };
        let says = self.play_says(cx);
        // As it is once the hint's shown.
        let this = cx.weak_entity();
        let hint = move |window: &mut Window, cx: &mut App| {
            let says = this.read_with(cx, |this, cx| this.play_says(cx)).unwrap_or_default();
            tip(says)(window, cx)
        };
        let focus = own_focus("play".into(), window, cx).tab_stop(true);
        let shade = colour(colours.on_accent);
        let mark = match is_loading {
            true => spins(px(13.), shade),
            false => {
                let mark = if is_playing { icon::PAUSE } else { icon::PLAY };
                icon(mark).size(px(13.)).text_color(shade).into_any_element()
            }
        };
        div()
            .id("play")
            .role(Role::Button)
            .aria_label(says)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(34.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(colour(colours.accent))
            .tooltip(hint)
            .child(under_pointer())
            .when(!is_loading, |it| {
                it.cursor_pointer().hover(|it| it.bg(colour(colours.accent_hover))).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.track.update(cx, Track::toggle);
                    }),
                )
            })
            .child(mark)
            .children(ring(&focus, 17., 0., window, cx))
            .into_any_element()
    }

    fn wave(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let track = self.track.read(cx);
        let (at, length, filled) = (track.at(), track.length(), self.filled(cx));
        let focus = own_focus("wave".into(), window, cx).tab_stop(true);
        let times: [(&str, &dyn std::fmt::Display); 2] =
            [("time", &clock(at)), ("duration", &clock(length))];
        let says = cx.t_with("media.video.timeOf", &times);
        let bars = self.bars.iter().enumerate().map(|(bar, loud)| {
            // At least 12 % of it, and 3 pixels.
            let high = ((loud * 100.).round().max(12.) / 100. * 28.).max(3.);
            let shade = match bar < filled {
                true => colour(colours.accent),
                false => colour(colours.fg_muted).opacity(0.45),
            };
            div().flex_1().max_w(px(4.)).h(px(high)).rounded(px(2.)).bg(shade)
        });
        let held = along(&self.track, &focus);
        div()
            .id("wave")
            .role(Role::Slider)
            .aria_label(cx.t("media.voice.seek"))
            .aria_value(says)
            .aria_numeric_value(at.round())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(length.round())
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .flex()
            .items_center()
            .gap(px(2.))
            .cursor_pointer()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.track.update(cx, |track, cx| track.key(event, cx)) {
                    cx.stop_propagation();
                }
            }))
            .children(bars)
            .child(held.absolute().inset_0())
            .children(ring(&focus, 4., 0., window, cx))
            .into_any_element()
    }

    /// `is_quiet`: without anything behind it until the pointer's on it.
    fn small_button(
        &self,
        id: &'static str,
        says: SharedString,
        hint: SharedString,
        is_quiet: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let focus = own_focus(id.into(), window, cx).tab_stop(true);
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(says)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .h(px(22.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .when(!is_quiet, |it| it.min_w(px(38.4)).bg(colour(colours.bg_subtle)))
            .group(id)
            .cursor_pointer()
            .hover(|it| it.bg(colour(colours.bg_hover)))
            .tooltip(tip(hint))
            .child(under_pointer())
            .children(ring(&focus, 10., 0., window, cx))
    }
}

/// Digits of one width, so that nothing moves as it counts.
pub fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

impl Render for Voice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.wait(cx);
        let colours = cx.colours();
        let track = self.track.read(cx);
        let (has_failed, at, speed) = (track.failed().is_some(), track.at(), track.speed());
        let time = if track.is_playing() || at > 0. { at } else { track.length() };
        let (says, shade) = match has_failed {
            true => (cx.t("media.voice.failed"), colours.danger_text),
            false => (clock(time).into(), colours.fg_muted),
        };
        let time = div()
            .flex_none()
            .min_w(px(33.8))
            .flex()
            .justify_end()
            .text_size(px(13.))
            .font_features(tabular())
            .text_color(colour(shade))
            .child(text(says));
        let speed = speed.to_string();
        let speed_says = cx.t_with("media.voice.speed", &[("rate", &speed)]);
        let hint = cx.t("media.voice.speedTitle");
        let speed = cx.t_with("media.voice.rate", &[("rate", &speed)]);
        let speed = self
            .small_button("speed", speed_says, hint, false, window, cx)
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .font_features(tabular())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.track.update(cx, Track::change_speed);
            }))
            .child(text(speed));
        let save = cx.t_with("media.attachment.download", &[("name", &self.name)]);
        let (of, name) = (self.of.clone(), self.name.clone());
        let mark = icon(icon::DOWNLOAD).size(px(12.)).text_color(colour(colours.fg_muted));
        let save = self
            .small_button("save", save.clone(), save, true, window, cx)
            .named_as(|| format!("save {name}"))
            .w(px(27.))
            .on_click(move |_: &ClickEvent, _, cx| downloads::save(&of, &name, cx))
            .child(mark.group_hover("save", |it| it.text_color(colour(colours.fg))));
        div()
            .map(|it| match self.is_in_box {
                true => it.flex_1().min_w_0().px(px(8.)).py(px(4.)),
                false => it.w(px(340.)).max_w_full().my(px(4.)).px(px(10.)).py(px(8.)),
            })
            .flex()
            .items_center()
            .gap(px(10.))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(24.))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .child(self.play_button(window, cx))
            .child(self.wave(window, cx))
            .child(time)
            .child(speed)
            // One that isn't sent yet is only listened to.
            .children((!self.is_in_box).then_some(save))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_as_loud_as_their_parts() {
        assert_eq!(bars(None), [0.15; BARS]);
        assert_eq!(bars(Some(&[])), [0.15; BARS]);
        let few = bars(Some(&[0, 255]));
        assert_eq!((few[0], few[19], few[20], few[39]), (0., 0., 1., 1.));
        let loud: Vec<u8> = (0..80).map(|n| if n % 2 == 0 { 255 } else { 0 }).collect();
        assert_eq!(bars(Some(&loud)), [0.5; BARS]);
    }

    #[test]
    fn time_is_told_as_a_clock_has_it() {
        for (seconds, says) in
            [(0., "0:00"), (5.9, "0:05"), (65., "1:05"), (3605., "1:00:05"), (f64::NAN, "0:00")]
        {
            assert_eq!(clock(seconds), says);
        }
    }
}
