//! A sound that was sent as a file (`AudioPlayer.jsx`): its name and size, play and pause, where it is, which can be changed, the
//! time, the speed, how loud it is (as the videos are), and saving it. Nothing's fetched before it's played.

use std::sync::Arc;

use gpui::{
    App, ClickEvent, Context, Div, Entity, FontWeight, KeyDownEvent, Render, Role, SharedString,
    Stateful, Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::attachment::Address;
use voicaw_video::Failed;

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clip::{Place, opens};
use crate::downloads::{self, Downloads, Status};
use crate::film::{set_loud, toggle_mute};
use crate::look::Looks;
use crate::messages::spins;
use crate::named::Named;
use crate::slider::Slider;
use crate::track::{Comes, Track, along};
use crate::ui::{colour, icon, text, tip, under_pointer};
use crate::voice::{clock, tabular};

const WIDTH: f32 = 400.;
/// How often it's drawn while it plays, in seconds of it: as often as a browser says where it is.
const OFTEN: f64 = 0.25;
/// The dot where it is.
const DOT: f32 = 12.;

pub struct SoundPlayer {
    of: Arc<Address>,
    name: SharedString,
    track: Entity<Track>,
    /// What's told of saving it.
    saving: Option<Status>,
    next: Option<Task<()>>,
}

impl SoundPlayer {
    /// `cx`: of what it's in, which is told when it turns out that it can't be played.
    pub fn made<V: 'static>(
        of: Arc<Address>,
        name: SharedString,
        cx: &mut Context<V>,
    ) -> Entity<Self> {
        let made = cx.new(|cx| Self::new(of, name, cx));
        cx.observe(&made, |_, _, cx| cx.notify()).detach();
        made
    }

    fn new(of: Arc<Address>, name: SharedString, cx: &mut Context<Self>) -> Self {
        let comes = Comes::Streamed(opens(&Place::Stored(of.clone())));
        let track = cx.new(|_| Track::new(comes, of.length));
        cx.observe(&track, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<Downloads>(|this, cx| {
            let now = downloads::status(&this.of, cx);
            if this.saving != now {
                this.saving = now;
                cx.notify();
            }
        })
        .detach();
        Self { saving: downloads::status(&of, cx), of, name, track, next: None }
    }

    /// It isn't what it says it is: then it's a file like any other.
    pub fn cant_play(&self, cx: &App) -> bool {
        self.track.read(cx).failed() == Some(Failed::Unreadable)
    }

    /// Under its name, and whether that's trouble.
    fn detail(&self, cx: &App) -> (SharedString, bool) {
        let track = self.track.read(cx);
        match self.saving {
            Some(Status::Coming(at)) if at > 0. && at < 1. => {
                let percent = (at * 100.).floor().to_string();
                (cx.t_with("media.attachment.downloading", &[("percent", &percent)]), false)
            }
            Some(Status::Failed) => (cx.t("media.attachment.downloadFailed"), true),
            _ if track.failed().is_some() => (cx.t("media.voice.failed"), true),
            _ => {
                let size = self.of.size.map(|size| downloads::in_words(size, cx));
                (size.unwrap_or_default(), false)
            }
        }
    }

    fn play(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let track = self.track.read(cx);
        let (is_playing, is_loading) = (track.is_playing(), track.is_loading());
        let label = if is_playing { "media.audio.pause" } else { "media.audio.play" };
        let label = cx.t_with(label, &[("name", &self.name)]);
        let focus = own_focus("play".into(), window, cx).tab_stop(true);
        let shade = colour(colours.on_accent);
        let mark = match is_loading {
            true => spins(px(14.), shade),
            false => {
                let mark = if is_playing { icon::PAUSE } else { icon::PLAY };
                icon(mark).size(px(14.)).text_color(shade).into_any_element()
            }
        };
        div()
            .id("play")
            .named_as(|| format!("play {}", self.name))
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(36.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(colour(colours.accent))
            .tooltip(tip(label))
            .child(under_pointer())
            .when(!is_loading, |it| {
                it.cursor_pointer().hover(|it| it.bg(colour(colours.accent_hover))).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.track.update(cx, Track::toggle);
                    }),
                )
            })
            .child(mark)
            .children(ring(&focus, 18., 0., window, cx))
    }

    /// Without anything behind it until the pointer's on it.
    fn button(
        &self,
        id: &'static str,
        (label, hint): (SharedString, SharedString),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let (behind, front) = (colour(colours.bg_hover), colour(colours.fg));
        let focus = own_focus(id.into(), window, cx).tab_stop(true);
        div()
            .id(id)
            .named_as(|| format!("{id} {}", self.name))
            .role(Role::Button)
            .aria_label(label)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .min_w(px(28.))
            .h(px(28.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .text_color(colour(colours.fg_muted))
            .group(id)
            .cursor_pointer()
            .hover(move |it| it.bg(behind).text_color(front))
            .tooltip(tip(hint))
            .child(under_pointer())
            .children(ring(&focus, 6., 0., window, cx))
    }

    fn save(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let says = cx.t_with("media.attachment.download", &[("name", &self.name)]);
        let is_busy = matches!(self.saving, Some(Status::Coming(_)));
        let (of, name) = (self.of.clone(), self.name.clone());
        let front = colour(cx.colours().fg);
        let mark = icon(icon::DOWNLOAD).size(px(13.)).text_color(colour(cx.colours().fg_muted));
        self.button("save", (says.clone(), says), window, cx)
            .map(|it| match is_busy {
                true => it.opacity(0.6),
                false => it.on_click(move |_: &ClickEvent, _, cx| downloads::save(&of, &name, cx)),
            })
            .child(mark.group_hover("save", move |it| it.text_color(front)))
    }

    /// Where it is, which is pressed or dragged on to go there.
    fn along(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let accent = colour(colours.accent);
        let track = self.track.read(cx);
        let (at, length, through) = (track.at(), track.length(), track.through() as f32);
        let times: [(&str, &dyn std::fmt::Display); 2] =
            [("time", &clock(at)), ("duration", &clock(length))];
        let says = cx.t_with("media.video.timeOf", &times);
        let focus = own_focus("along".into(), window, cx).tab_stop(true);
        let done = div().h_full().w(relative(through)).rounded(px(2.)).bg(accent);
        let dot = div()
            .absolute()
            .top(px((4. - DOT) / 2.))
            .left(relative(through))
            .ml(px(-DOT / 2.))
            .size(px(DOT))
            .rounded_full()
            .bg(accent);
        let line = div()
            .relative()
            .flex_1()
            .h(px(4.))
            .rounded(px(2.))
            .bg(colour(colours.fg_muted).opacity(0.4))
            .child(done)
            .child(dot);
        div()
            .id("along")
            .named_as(|| format!("along {}", self.name))
            .role(Role::Slider)
            .aria_label(cx.t_with("media.audio.seek", &[("name", &self.name)]))
            .aria_value(says)
            .aria_numeric_value(at.round())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(length.round())
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(24.))
            .mx(px(6.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.track.update(cx, |track, cx| track.key(event, cx)) {
                    cx.stop_propagation();
                }
            }))
            .child(line)
            .child(along(&self.track, &focus).absolute().inset_0())
            .children(ring(&focus, 4., 2., window, cx))
    }

    fn speed(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let speed = self.track.read(cx).speed().to_string();
        let label = cx.t_with("media.voice.speed", &[("rate", &speed)]);
        let words = (label, cx.t("media.voice.speedTitle"));
        let says = cx.t_with("media.voice.rate", &[("rate", &speed)]);
        self.button("speed", words, window, cx)
            .min_w(px(40.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.track.update(cx, Track::change_speed);
            }))
            .child(text(says))
    }

    fn loud(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let heard = cx.settings().video_loudness.heard();
        let mark = match heard {
            0. => icon::VOLUME_XMARK,
            it if it < 0.5 => icon::VOLUME_LOW,
            _ => icon::VOLUME_HIGH,
        };
        let says = cx.t(if heard == 0. { "common.unmute" } else { "common.mute" });
        let front = colour(cx.colours().fg);
        let mark = icon(mark).size(px(13.)).text_color(colour(cx.colours().fg_muted));
        let mute = self
            .button("mute", (says.clone(), says), window, cx)
            .on_click(|_: &ClickEvent, _, cx| toggle_mute(cx))
            .child(mark.group_hover("mute", move |it| it.text_color(front)));
        let label = cx.t("media.video.volume");
        let slider = Slider::new("volume", label, 0. ..=1., 0.05, heard, |to, _, cx| {
            set_loud(to, cx);
        })
        .thin();
        let slider = div().w(px(56.)).flex().child(slider);
        div().flex_none().flex().items_center().child(mute).child(slider)
    }
}

impl Render for SoundPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let loud = cx.settings().video_loudness.heard();
        self.track.update(cx, |track, _| track.set_loud(loud));
        self.next = self.track.read(cx).wait(OFTEN, cx);
        let colours = cx.colours();
        let muted = colour(colours.fg_muted);
        let track = self.track.read(cx);
        let (at, length) = (clock(track.at()), track.length());
        let time = if length > 0. { format!("{at} / {}", clock(length)) } else { at };
        let (detail, is_trouble) = self.detail(cx);
        let shade = if is_trouble { colour(colours.danger_text) } else { muted };
        let small = |shade| div().text_size(px(12.)).font_features(tabular()).text_color(shade);
        let name = div()
            .id("name")
            .truncate()
            .text_color(colour(colours.fg))
            .tooltip(tip(self.name.clone()))
            .child(text(self.name.clone()));
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(name)
            .child(small(shade).line_height(px(19.2)).child(text(detail)));
        let row = || div().w_full().min_w_0().flex().items_center().gap(px(8.));
        let first = row().child(self.play(window, cx)).child(words).child(self.save(window, cx));
        let second = row()
            .child(self.along(window, cx))
            .child(small(muted).flex_none().child(text(time)))
            .child(self.speed(window, cx))
            .child(self.loud(window, cx));
        div()
            .named_as(|| format!("sound {}", self.name))
            .w(px(WIDTH))
            .max_w_full()
            .my(px(4.))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(8.))
            .bg(colour(colours.bg_elevated))
            .child(first)
            .child(second)
    }
}
