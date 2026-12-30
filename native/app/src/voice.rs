//! A voice message in a message (`VoiceMessage.jsx`): play and pause, how loud each part of it is, filled as it plays,
//! which is pressed or dragged on to go there, the time and the speed.

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::unbounded;
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, DispatchPhase, Div, Entity,
    FocusHandle, FontFeatures, FontWeight, Global, Hitbox, HitboxBehavior, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, Role, SharedString,
    Stateful, Task, Transformation, WeakEntity, Window, canvas, div, percentage, prelude::*, px,
};
use voicaw_client::attachment::{Address, Stored};
use voicaw_video::{Player, Video};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::downloads;
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{self, Source};
use crate::ui::{colour, icon, text, tip, under_pointer};
use crate::video::{Heard, Shared, decoder, speakers};

const BARS: usize = 40;
/// Times as fast as it was said.
const SPEEDS: [f64; 3] = [1., 1.5, 2.];
/// How far an arrow key goes.
const KEY: f64 = 5.;

/// The one that plays: another one that starts pauses it.
struct Plays(WeakEntity<Voice>);

impl Global for Plays {}

enum State {
    /// Only fetched once somebody wants to hear it.
    Waiting,
    Loading {
        _task: Task<()>,
    },
    Here(Player),
    Failed,
}

pub struct Voice {
    of: Arc<Address>,
    name: SharedString,
    bars: [f32; BARS],
    state: State,
    speed: usize,
    /// Where it's to start, in seconds, once it's here.
    from: f64,
    /// In seconds, as the file has it: known once it's been here.
    length: Option<f64>,
    is_held: bool,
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
    pub fn new(of: Arc<Address>, name: SharedString) -> Self {
        let bars = bars(of.voice.iter().flatten().next().map(Vec::as_slice));
        let state = State::Waiting;
        Self {
            of,
            name,
            bars,
            state,
            speed: 0,
            from: 0.,
            length: None,
            is_held: false,
            is_in_box: false,
            next: None,
        }
    }

    /// As wide as there's room, and lower.
    pub fn in_the_box(mut self) -> Self {
        self.is_in_box = true;
        self
    }

    fn player(&self) -> Option<&Player> {
        match &self.state {
            State::Here(player) => Some(player),
            _ => None,
        }
    }

    fn is_playing(&self) -> bool {
        self.player().map(Player::status).is_some_and(|it| it.playing && it.failed.is_none())
    }

    fn has_failed(&self) -> bool {
        matches!(self.state, State::Failed)
            || self.player().is_some_and(|player| player.status().failed.is_some())
    }

    /// In seconds. What the file says, or else its message.
    fn length(&self) -> f64 {
        self.length.or(self.of.length).unwrap_or(0.)
    }

    /// Where it is, in seconds. Once it has ended, at its start again.
    fn at(&self) -> f64 {
        match self.player().map(Player::status) {
            Some(status) if status.ended => 0.,
            Some(status) => status.at.as_secs_f64(),
            None => self.from,
        }
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        if let Some(Plays(before)) = cx.try_global::<Plays>()
            && *before != this
        {
            // Fails only if its message is gone.
            let _ = before.clone().update(cx, |before, cx| before.leave(cx));
        }
        cx.set_global(Plays(this));
        match &self.state {
            State::Here(player) => player.play(),
            State::Loading { .. } => {}
            State::Waiting | State::Failed => self.load(cx),
        }
        cx.notify();
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        if let State::Here(player) = &self.state {
            player.pause();
        }
        cx.notify();
    }

    /// Another one was started: this one stays where it is, without a decoder waiting for it.
    fn leave(&mut self, cx: &mut Context<Self>) {
        if !self.has_failed() {
            self.from = self.at();
            self.state = State::Waiting;
        }
        cx.notify();
    }

    /// The player says how it's going.
    fn look(&mut self, cx: &mut Context<Self>) {
        let Some(status) = self.player().map(Player::status) else { return };
        let known = status.about.and_then(|about| about.length).filter(|it| !it.is_zero());
        // Some recordings don't say: then it's known at the end.
        let known = known.or(status.ended.then_some(status.at));
        self.length = known.map(|length| length.as_secs_f64()).or(self.length);
        cx.notify();
    }

    /// All of it, as it's small, then plays it.
    fn load(&mut self, cx: &mut Context<Self>) {
        let coming = pictures::file(&Source::Stored(Stored::File(self.of.clone())), cx);
        let task = cx.spawn(async move |this, cx| {
            let file = coming.await;
            let _ = this.update(cx, |this, cx| {
                this.state = match file.and_then(|file| this.open(file, cx)) {
                    Some(player) => State::Here(player),
                    None => State::Failed,
                };
                cx.notify();
            });
        });
        self.state = State::Loading { _task: task };
    }

    fn open(&self, file: Arc<Vec<u8>>, cx: &mut Context<Self>) -> Option<Player> {
        let decoder = decoder().ok()?;
        let open = move |_| Video::open(&decoder, Cursor::new(Shared(file.clone())), false);
        let Heard { sound, playing } = cx.default_global::<Heard>().clone();
        let (changed, mut changes) = unbounded();
        let changed = move || drop(changed.unbounded_send(()));
        let player = Player::new(open, speakers(sound, None, playing), changed).ok()?;
        cx.spawn(async move |this, cx| {
            while changes.next().await.is_some() {
                if this.update(cx, |this, cx| this.look(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        player.set_speed(SPEEDS[self.speed]);
        if self.from > 0. {
            player.seek(Duration::from_secs_f64(self.from));
        }
        player.play();
        Some(player)
    }

    /// `part`: how far through it, from 0 to 1. One that isn't here yet is fetched, and plays from there.
    fn seek(&mut self, part: f64, cx: &mut Context<Self>) {
        let to = part.clamp(0., 1.) * self.length();
        match &self.state {
            State::Here(player) => player.seek(Duration::from_secs_f64(to)),
            // It was here, and is only kept where it is.
            State::Waiting if self.length.is_some() => self.from = to,
            _ => {
                self.from = to;
                self.play(cx);
            }
        }
        cx.notify();
    }

    fn change_speed(&mut self, cx: &mut Context<Self>) {
        self.speed = (self.speed + 1) % SPEEDS.len();
        if let Some(player) = self.player() {
            player.set_speed(SPEEDS[self.speed]);
        }
        cx.notify();
    }

    /// How many bars are filled.
    fn filled(&self) -> usize {
        let length = self.length();
        if length <= 0. {
            return 0;
        }
        let through = self.at() / length * BARS as f64;
        (through + 0.5).floor().clamp(0., BARS as f64) as usize
    }

    /// Nothing's drawn until something looks different.
    fn wait(&mut self, cx: &mut Context<Self>) {
        self.next = None;
        let Some(status) = self.player().map(Player::status) else { return };
        if !status.playing || status.waiting {
            return;
        }
        let (at, length) = (self.at(), self.length());
        let second = at.floor() + 1. - at;
        let bar = (self.filled() as f64 + 0.5) / BARS as f64 * length - at;
        let soonest = if bar > 0. { bar.min(second) } else { second };
        let time = Duration::from_secs_f64((soonest / SPEEDS[self.speed]).max(0.) + 0.005);
        self.next = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
    }

    fn play_says(&self, cx: &App) -> SharedString {
        cx.t(if self.is_playing() { "media.voice.pause" } else { "media.voice.play" })
    }

    fn play_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let is_playing = self.is_playing();
        let is_loading = matches!(self.state, State::Loading { .. });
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
            true => {
                let mark = icon(icon::SPINNER).size(px(13.)).text_color(shade);
                let turns = Animation::new(Duration::from_secs(2)).repeat();
                mark.with_animation("spins", turns, |mark, at| {
                    mark.with_transformation(Transformation::rotate(percentage(at)))
                })
                .into_any_element()
            }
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
                    cx.listener(|this, _: &ClickEvent, _, cx| match this.is_playing() {
                        true => this.pause(cx),
                        false => this.play(cx),
                    }),
                )
            })
            .child(mark)
            .children(ring(&focus, 17., 0., window, cx))
            .into_any_element()
    }

    fn wave(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let (at, length, filled) = (self.at(), self.length(), self.filled());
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
        let this = cx.entity();
        let held =
            canvas(|bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal), {
                let focus = focus.clone();
                move |_, wave, window, _| drags(&this, &focus, wave, window)
            });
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
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let by = match event.keystroke.key.as_str() {
                    "left" => -KEY,
                    "right" => KEY,
                    _ => return,
                };
                cx.stop_propagation();
                let length = this.length();
                if length > 0. {
                    this.seek((this.at() + by) / length, cx);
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

/// Where it's pressed it goes to, and on from there while it's held, wherever the pointer is by then.
fn drags(this: &Entity<Voice>, focus: &FocusHandle, wave: Hitbox, window: &mut Window) {
    let bounds = wave.bounds;
    let part = move |x: Pixels| f64::from((x - bounds.left()) / bounds.size.width.max(px(1.)));
    let (pressed, focus) = (this.clone(), focus.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        let is_it = event.button == MouseButton::Left && wave.is_hovered(window);
        if phase == DispatchPhase::Bubble && is_it {
            // No text is selected by it.
            window.prevent_default();
            cx.stop_propagation();
            window.focus(&focus, cx);
            pressed.update(cx, |this, cx| {
                this.is_held = true;
                this.seek(part(event.position.x), cx);
            });
        }
    });
    let moved = this.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && moved.read(cx).is_held {
            cx.stop_propagation();
            moved.update(cx, |this, cx| {
                if this.player().is_some() {
                    this.seek(part(event.position.x), cx);
                }
            });
        }
    });
    let let_go = this.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx: &mut App| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            let_go.update(cx, |this, _| this.is_held = false);
        }
    });
}

/// Digits of one width, so that nothing moves as it counts.
pub fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

impl Render for Voice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.wait(cx);
        let colours = cx.colours();
        let has_failed = self.has_failed();
        let at = self.at();
        let time = if self.is_playing() || at > 0. { at } else { self.length() };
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
        let speed = SPEEDS[self.speed].to_string();
        let speed_says = cx.t_with("media.voice.speed", &[("rate", &speed)]);
        let hint = cx.t("media.voice.speedTitle");
        let speed = cx.t_with("media.voice.rate", &[("rate", &speed)]);
        let speed = self
            .small_button("speed", speed_says, hint, false, window, cx)
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .font_features(tabular())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_speed(cx)))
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
