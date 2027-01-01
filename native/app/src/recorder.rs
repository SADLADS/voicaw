//! A voice message being recorded, in the message box's place (`VoiceRecorder.jsx`, `hooks/useVoiceRecording.js`): how long and
//! how loud it is so far, Stop, to listen to it first, Delete and Send.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, Entity, EventEmitter,
    FocusHandle, Focusable, Hsla, Render, Role, SharedString, Stateful, Task, Window, div,
    prelude::*, px,
};
use voicaw_client::attachment::{Known, Source};
use voicaw_client::chat::Attached;
use voicaw_client::voice_message::{LONGEST, MEASURED, heights, waveform};
use voicaw_desktop::awake::Awake;
use voicaw_sound::{ALWAYS_OPEN_DB, Error, Microphone, Noise, Opens, RATE, Recording, Settings};

use crate::assets::icon;
use crate::button::ring;
use crate::look::Looks;
use crate::named::Named;
use crate::shell;
use crate::ui::{colour, icon, text, tip, under_pointer};
use crate::video::Heard;
use crate::voice::{Voice, clock, tabular};

/// Bars, a tenth of a second each: the last few seconds.
const BARS: usize = 40;
const NAME: &str = "voice-message.webm";
const KIND: &str = "audio/webm;codecs=opus";
/// Frames of 10 ms between two measurements.
const TOGETHER: usize = 100 / MEASURED;

pub enum Told {
    /// Nothing's to be sent. What went wrong, if something did.
    Over(Option<SharedString>),
    Send(Attached),
}

enum State {
    /// Until there's a microphone.
    Starting,
    Recording(Microphone),
    /// Stopped: to be listened to before it's sent.
    Done {
        file: Attached,
        player: Entity<Voice>,
    },
}

/// What the microphone's thread has so far.
struct Taken {
    /// None once it's stopped.
    recording: Option<Recording>,
    loud: Vec<f64>,
    /// Of the frames since: the sum of their squares, and how many.
    since: (f64, usize),
}

/// What it tells, ten times a second.
enum News {
    More,
    /// The microphone's gone.
    Lost,
}

impl Taken {
    /// Whether there's something new to show.
    fn hear(&mut self, frame: &voicaw_sound::Frame) -> bool {
        let Some(recording) = &mut self.recording else { return false };
        recording.hear(frame);
        self.since.0 += frame.iter().map(|it| f64::from(*it).powi(2)).sum::<f64>();
        self.since.1 += frame.len();
        if self.since.1 < TOGETHER * frame.len() {
            return false;
        }
        let (sum, count) = std::mem::take(&mut self.since);
        self.loud.push((sum / count as f64).sqrt());
        true
    }
}

pub struct Recorder {
    state: State,
    taken: Arc<Mutex<Taken>>,
    /// It's sent as soon as it's a file.
    is_sending: bool,
    /// The Send button's.
    focus: FocusHandle,
    /// The screen, while it records.
    awake: Option<Awake>,
    _work: Task<()>,
}

impl EventEmitter<Told> for Recorder {}

impl Focusable for Recorder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// As the browser records one: it's a message, not a call.
fn settings() -> Settings {
    Settings {
        echo_cancelling: true,
        automatic_gain: true,
        noise: Noise::WebRtc,
        volume: 1.,
        gate: Opens::From(ALWAYS_OPEN_DB),
        is_held_back: false,
    }
}

impl Recorder {
    pub fn new(recording: Recording, cx: &mut Context<Self>) -> Self {
        let taken = Taken { recording: Some(recording), loud: Vec::new(), since: (0., 0) };
        let taken = Arc::new(Mutex::new(taken));
        let (tell, mut told) = unbounded();
        let Heard { sound, playing } = cx.default_global::<Heard>().clone();
        let hears = hears(taken.clone(), tell);
        let opening = cx
            .background_executor()
            .spawn(async move { Microphone::open(&sound, None, settings(), &playing, hears) });
        let work = cx.spawn(async move |this, cx| {
            let opened = opening.await;
            // Fails when it was deleted meanwhile: the microphone goes with it.
            let is_open = this.update(cx, |this, cx| {
                cx.notify();
                match opened {
                    Ok(microphone) => {
                        this.state = State::Recording(microphone);
                        true
                    }
                    Err(why) => {
                        let says = match why {
                            Error::NotAllowed => "media.voice.micBlocked",
                            _ => "media.voice.micFailed",
                        };
                        cx.emit(Told::Over(Some(cx.t(says))));
                        false
                    }
                }
            });
            if !is_open.unwrap_or(false) {
                return;
            }
            while let Some(news) = told.next().await {
                let goes_on = this.update(cx, |this, cx| {
                    cx.notify();
                    // What was said until then can still be sent.
                    let is_over = matches!(news, News::Lost) || this.seconds() >= LONGEST;
                    if is_over {
                        this.stop(cx);
                    }
                    !is_over
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        });
        // Closing it waits for the system.
        cx.on_release(|this, cx| this.close(cx)).detach();
        let focus = cx.focus_handle().tab_stop(true);
        let awake = Some(shell::keep_awake(cx.t("media.voice.recording")));
        Self { state: State::Starting, taken, is_sending: false, focus, awake, _work: work }
    }

    fn close(&mut self, cx: &App) {
        self.awake = None;
        if let State::Recording(microphone) = std::mem::replace(&mut self.state, State::Starting) {
            cx.background_executor().spawn(async move { drop(microphone) }).detach();
        }
    }

    fn seconds(&self) -> f64 {
        let taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        taken.recording.as_ref().map_or(0., Recording::seconds)
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Recording(_)) {
            return;
        }
        let (recording, loud) = {
            let mut taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
            (taken.recording.take(), std::mem::take(&mut taken.loud))
        };
        self.close(cx);
        let Some(recording) = recording else { return };
        let known = Known {
            length: Some(recording.seconds()),
            voice: Some(waveform(&loud)),
            ..Known::default()
        };
        // Quick: everything's encoded already.
        let (file, looking) = Attached::new(NAME, KIND, Source::memory(recording.file()));
        looking.found(known);
        if self.is_sending {
            return cx.emit(Told::Send(file));
        }
        let of = Arc::new(file.address());
        let player = cx.new(|cx| Voice::new(of, NAME.into(), cx).in_the_box());
        self.state = State::Done { file, player };
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        match &self.state {
            State::Starting => {}
            State::Recording(_) => {
                self.is_sending = true;
                self.stop(cx);
            }
            State::Done { file, .. } => cx.emit(Told::Send(file.clone())),
        }
    }

    fn time(&self, is_live: bool, cx: &App) -> Div {
        let colours = cx.colours();
        let dot = div().size(px(10.)).rounded_full();
        let dot = match is_live {
            true if cx.reduce_motion() => dot.bg(colour(colours.danger)).into_any_element(),
            true => {
                let pulses = Animation::new(Duration::from_millis(1200)).repeat();
                dot.bg(colour(colours.danger))
                    .with_animation("live", pulses, |dot, at| {
                        // There and back, slower at both ends.
                        let part = (1. - (at * std::f32::consts::TAU).cos()) / 2.;
                        dot.opacity(1. - 0.7 * part)
                    })
                    .into_any_element()
            }
            false => dot.bg(colour(colours.fg_muted)).into_any_element(),
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .font_features(tabular())
            .child(dot)
            .child(text(clock(self.seconds())))
    }

    /// The newest at its right.
    fn wave(&self, cx: &App) -> Div {
        let shade = colour(cx.colours().danger).opacity(0.8);
        let heights = {
            let taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
            heights(&taken.loud)
        };
        let last = &heights[heights.len().saturating_sub(BARS)..];
        let bars = std::iter::repeat_n(&0., BARS - last.len()).chain(last).map(|height| {
            // At least 8 % of it, and 3 pixels.
            let high = ((height * 100.).round().max(8.) / 100. * 28.).max(3.);
            div().flex_1().max_w(px(4.)).h(px(high as f32)).rounded(px(2.)).bg(shade)
        });
        let wave = div().flex_1().min_w_0().h(px(28.)).flex().items_center().gap(px(2.));
        wave.children(bars)
    }
}

/// On the microphone's own thread.
fn hears(
    taken: Arc<Mutex<Taken>>,
    tell: UnboundedSender<News>,
) -> impl FnMut(voicaw_sound::Heard) + Send + 'static {
    move |heard| {
        let news = match heard {
            voicaw_sound::Heard::Frame(frame, _) => {
                let mut taken = taken.lock().unwrap_or_else(PoisonError::into_inner);
                taken.hear(frame).then_some(News::More)
            }
            voicaw_sound::Heard::Lost => Some(News::Lost),
        };
        if let Some(news) = news {
            // Fails when it's over.
            let _ = tell.unbounded_send(news);
        }
    }
}

/// A button's colours: behind it, the same with the pointer on it (none: it does nothing now), and its icon's.
type Shades = (Hsla, Option<Hsla>, Hsla);

fn button(
    id: &'static str,
    label: SharedString,
    sign: &'static str,
    (behind, over, front): Shades,
    focus: &FocusHandle,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .track_focus(focus)
        .relative()
        .flex_none()
        .size(px(36.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(behind)
        .tooltip(tip(label))
        .child(under_pointer())
        .map(|it| match over {
            Some(over) => it.cursor_pointer().hover(move |it| it.bg(over)),
            None => it.opacity(0.5),
        })
        .child(icon(sign).size(px(16.)).text_color(front))
        .children(ring(focus, 18., 0., window, cx))
}

impl Render for Recorder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let (hover, front) = (colour(colours.bg_hover), colour(colours.fg));
        let is_live = matches!(self.state, State::Recording(_));
        let own = |id: &'static str, window: &mut Window, cx: &mut App| {
            crate::button::own_focus(id.into(), window, cx).tab_stop(true)
        };
        let shades = (gpui::transparent_black(), Some(hover), colour(colours.danger_text));
        let focus = own("delete", window, cx);
        let says = cx.t("media.voice.delete");
        let delete = button("delete", says, icon::TRASH, shades, &focus, window, cx)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Told::Over(None))));
        let middle: Vec<AnyElement> = match &self.state {
            State::Done { player, .. } => vec![player.clone().into_any_element()],
            _ => {
                let focus = own("stop", window, cx);
                let shades = (colour(colours.bg_subtle), is_live.then_some(hover), front);
                let says = cx.t("media.voice.stop");
                let stop = button("stop", says, icon::STOP, shades, &focus, window, cx).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.stop(cx);
                        window.focus(&this.focus, cx);
                    }),
                );
                vec![
                    self.time(is_live, cx).into_any_element(),
                    self.wave(cx).into_any_element(),
                    stop.named("stop-recording").into_any_element(),
                ]
            }
        };
        let is_ready = !matches!(self.state, State::Starting);
        let over = is_ready.then(|| colour(colours.accent_hover));
        let shades = (colour(colours.accent), over, colour(colours.on_accent));
        let says = cx.t("media.voice.send");
        let send = button("send", says, icon::PAPER_PLANE, shades, &self.focus, window, cx)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx)));
        div()
            .id("recorder")
            .role(Role::Group)
            .aria_label(cx.t("media.voice.recording"))
            .flex_1()
            .min_w_0()
            .min_h(px(40.))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(10.))
            .text_color(front)
            .child(delete.named("delete-recording"))
            .children(middle)
            .child(send.named("send-recording"))
            .named("recorder")
    }
}

/// Frames in a second are what [`MEASURED`] counts on.
const _: () = assert!(RATE as usize / voicaw_sound::FRAME == 100);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_measured_ten_times_a_second() {
        let recording = Recording::new();
        let mut taken = Taken { recording, loud: Vec::new(), since: (0., 0) };
        let frame = |loud: f32| [loud; voicaw_sound::FRAME];
        let told = (0..25).filter(|n| taken.hear(&frame(if *n < 10 { 0.5 } else { 0.1 }))).count();
        assert_eq!(told, 2);
        assert!((taken.loud[0] - 0.5).abs() < 1e-6 && (taken.loud[1] - 0.1).abs() < 1e-6);
        taken.recording = None;
        assert!(!(0..20).any(|_| taken.hear(&frame(1.))), "nothing's heard once it's stopped");
    }
}
