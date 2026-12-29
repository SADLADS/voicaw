//! A video in a message (`VideoPlayer.jsx`): its poster with a play button, how long and large it is and a button that saves
//! it, and played where it is. Nothing but the poster is fetched before that, or of another site's its first picture.

use std::f32::consts::TAU;
use std::fmt::Display;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, Hsla,
    KeyDownEvent, PathBuilder, Render, Role, SharedString, Window, canvas, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};
use voicaw_client::attachment::{Address, Store, Stored};
use voicaw_client::chat::file_name;
use voicaw_client::encryption::Media;
use voicaw_client::outside::Outside;
use voicaw_client::theme::{Colour, DURATION_BASE};
use voicaw_video::{Error, Failed};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::downloads::{self, Downloads, Status};
use crate::look::Looks;
use crate::pictures::{Picture, PictureView, Shape, Source, cover};
use crate::ui::{Moves, colour, falls, icon, moving, text, tip, under_pointer};
use crate::video::{self, Changed, Opens, VideoView};
use crate::voice::{clock, tabular};

const MOST: (f32, f32) = (420., 360.);
const RADIUS: f32 = 8.;
/// How far an arrow key goes.
const KEY: Duration = Duration::from_secs(5);
const GROWS: Moves =
    Moves { lasts: Duration::from_millis(DURATION_BASE as u64), ease: [0.25, 0.1, 0.25, 1.] };

/// Where it is.
#[derive(Clone, PartialEq)]
enum Place {
    Stored(Arc<Address>),
    Site(String),
}

pub struct Clip {
    place: Place,
    name: SharedString,
    /// Width and height, if its message says.
    shape: Option<(u32, u32)>,
    poster: Option<Entity<PictureView>>,
    /// While it's a spoiler nobody has looked at: what's under the cover, if there's anything.
    cover: Option<Entity<PictureView>>,
    is_covered: bool,
    video: Entity<VideoView>,
    has_started: bool,
    /// Its first picture was asked for.
    has_peeked: bool,
    is_over_play: bool,
    /// What's told of saving it.
    status: Option<Status>,
}

fn opens(place: &Place) -> Opens {
    // As they read the system's certificates.
    static OUTSIDE: OnceLock<Option<Outside>> = OnceLock::new();
    let place = place.clone();
    let gone = || Error::File(std::io::ErrorKind::NotConnected.into());
    Arc::new(move |graphics_card, want| {
        let file = match &place {
            Place::Stored(of) => {
                Store::get().and_then(|store| store.stream(of, want).ok()).ok_or_else(gone)?
            }
            Place::Site(address) => {
                let outside = OUTSIDE.get_or_init(Outside::new).as_ref().ok_or_else(gone)?;
                outside.stream(address, want).map_err(Error::File)?
            }
        };
        video::open(file, graphics_card)
    })
}

impl Clip {
    /// One of the server's files.
    pub fn stored(of: Arc<Address>, name: SharedString, cx: &mut Context<Self>) -> Self {
        let small = of.poster.as_ref().map(|_| Source::Stored(Stored::Small(of.clone())));
        let (shape, is_covered) = (of.shape, of.is_spoiler);
        let mut this = Self::new(Place::Stored(of.clone()), name, shape, small, cx);
        this.is_covered = is_covered;
        if is_covered && let Some(poster) = &this.poster {
            let mut of = poster.read(cx).of().clone();
            of.is_spoiler = true;
            // As large as the video, whatever its poster is.
            of.size = Some(shape.unwrap_or((MOST.0 as u32, MOST.0 as u32 * 9 / 16)));
            let view = cx.new(|cx| PictureView::new(of, Shape::Alone, cx));
            cx.observe(&view, |this, view, cx| {
                this.is_covered &= view.read(cx).is_covered();
                cx.notify();
            })
            .detach();
            this.cover = Some(view);
        }
        this.status = downloads::status(&of, cx);
        cx.observe_global::<Downloads>(move |this, cx| {
            let now = downloads::status(&of, cx);
            if this.status != now {
                this.status = now;
                cx.notify();
            }
        })
        .detach();
        this
    }

    /// Another site's. `link`: what's in the message.
    pub fn of_site(
        file: Media,
        link: &str,
        poster: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let shape = file.width.zip(file.height);
        let name = file_name(link).into();
        Self::new(Place::Site(file.url), name, shape, poster.map(Source::Site), cx)
    }

    fn new(
        place: Place,
        name: SharedString,
        shape: Option<(u32, u32)>,
        poster: Option<Source>,
        cx: &mut Context<Self>,
    ) -> Self {
        let opens = opens(&place);
        let video = cx.new(|cx| VideoView::new(opens, cx).rounded(px(RADIUS)));
        cx.subscribe(&video, |_, _, _: &Changed, cx| cx.notify()).detach();
        let poster = poster.map(|source| {
            let of = Picture { source, size: shape, name: name.clone(), is_spoiler: false };
            cx.new(|cx| PictureView::new(of, Shape::Within, cx))
        });
        let (cover, is_covered, status) = (None, false, None);
        let (has_started, has_peeked, is_over_play) = (false, false, false);
        Self {
            place,
            name,
            shape,
            poster,
            cover,
            is_covered,
            video,
            has_started,
            has_peeked,
            is_over_play,
            status,
        }
    }

    pub fn is_of_site(&self, url: &str) -> bool {
        matches!(&self.place, Place::Site(it) if it == url)
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        let status = self.video.read(cx).status();
        if status.failed.is_some() {
            return;
        }
        self.has_started = true;
        self.video.update(cx, |video, cx| match status.playing {
            true => video.pause(cx),
            false => video.play(cx),
        });
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let status = self.video.read(cx).status();
        let to = match event.keystroke.key.as_str() {
            "space" | "k" if !event.keystroke.modifiers.modified() => {
                self.toggle(cx);
                None
            }
            "left" if self.has_started => Some(status.at.saturating_sub(KEY)),
            "right" if self.has_started => Some(status.at + KEY),
            _ => return,
        };
        cx.stop_propagation();
        if let Some(to) = to {
            self.video.update(cx, |video, cx| video.seek(to, cx));
        }
    }

    /// It's seen just now. Another site's shows how it begins, unless Settings → Privacy says to ask first.
    fn see(&mut self, cx: &mut Context<Self>) {
        let is_its = matches!(self.place, Place::Site(_)) && cx.settings().privacy.link_pictures;
        if is_its && !self.is_covered && !self.has_peeked && !self.has_started {
            self.has_peeked = true;
            self.video.update(cx, |video, cx| video.peek(cx));
        }
    }

    /// As large as it is, or 16 to 9 until that's known.
    fn frame(&self, cx: &App) -> Div {
        let about = self.video.read(cx).status().about.and_then(|about| about.picture);
        let shape = self.shape.or(about.map(|size| (size.width, size.height)));
        let (width, height) = shape
            .filter(|(width, height)| *width > 0 && *height > 0)
            .map_or((MOST.0, MOST.0 * 9. / 16.), |(width, height)| (width as f32, height as f32));
        let scale = (MOST.0 / width).min(MOST.1 / height).min(1.);
        div()
            .relative()
            .my(px(4.))
            .w(px((width * scale).round()))
            .max_w_full()
            .aspect_ratio(width / height)
            .rounded(px(RADIUS))
    }

    /// Without anything of it to be seen.
    fn blank(cx: &App) -> Div {
        let colours = cx.colours();
        let shades = linear_gradient(
            135.,
            linear_color_stop(colour(colours.bg_elevated), 0.),
            linear_color_stop(colour(colours.bg_subtle), 1.),
        );
        div().absolute().inset_0().rounded(px(RADIUS)).bg(shades)
    }

    /// In the middle, until it's played.
    fn play_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let focus = own_focus("play".into(), window, cx).tab_stop(true);
        let is_lit =
            self.is_over_play || focus.is_focused(window) && window.last_input_was_keyboard();
        let larger = moving("larger", if is_lit { 1. } else { 0. }, GROWS, window, cx);
        let side = 56. * (1. + 0.08 * larger);
        // Its shadow is under it too, which makes it as dark as today's.
        let shade = gpui::black().opacity(0.4).blend(colour(cx.colours().accent).opacity(larger));
        let shadow = falls(Colour(0x0000_0059), 2., 12.);
        let button = div()
            .id("play")
            .role(Role::Button)
            .aria_label(cx.t_with("media.video.playName", &[("name", &self.name)]))
            .track_focus(&focus)
            .size(px(side))
            .pl(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(shade)
            .shadow(vec![shadow])
            .cursor_pointer()
            .on_hover(cx.listener(|this, is_over, _, cx| {
                this.is_over_play = *is_over;
                cx.notify();
            }))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.toggle(cx);
            }))
            .child(icon(icon::PLAY).size(px(22. * side / 56.)).text_color(gpui::white()));
        middle().child(button).into_any_element()
    }

    /// How long and large it is.
    fn badge(&self, cx: &App) -> Div {
        let known = match &self.place {
            Place::Stored(of) => of.length,
            Place::Site(_) => None,
        };
        let about = self.video.read(cx).status().about.and_then(|about| about.length);
        let length = about.map(|length| length.as_secs_f64()).or(known).filter(|it| *it > 0.);
        let size = match &self.place {
            Place::Stored(of) => of.size.filter(|size| *size > 0),
            Place::Site(_) => None,
        };
        let says =
            [length.map(clock).map(Into::into), size.map(|size| downloads::in_words(size, cx))];
        div().absolute().left(px(8.)).bottom(px(8.)).flex().gap(px(6.)).children(
            says.into_iter().flatten().map(|says: SharedString| {
                div()
                    .px(px(7.))
                    .py(px(2.))
                    .rounded(px(10.))
                    .bg(gpui::black().opacity(0.65))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular())
                    .child(text(says))
            }),
        )
    }

    /// `is_corner`: over its picture. Or else beside Retry.
    fn save_button(
        &self,
        is_corner: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Place::Stored(of) = &self.place else { return None };
        let coming = match self.status {
            Some(Status::Coming(at)) => Some(at),
            _ => None,
        };
        let has_failed = self.status == Some(Status::Failed);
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
                .size(px(if is_corner { 15. } else { 13. }))
                .text_color(gpui::white())
                .into_any_element(),
        };
        let (of, name) = (of.clone(), self.name.clone());
        let button = div()
            .id("save")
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
        Some(if is_corner {
            button
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .w(px(32.))
                .bg(gpui::black().opacity(0.6))
                .opacity(0.9)
                .group_hover("video", |it| it.opacity(1.))
                .into_any_element()
        } else {
            button
                .relative()
                .px(px(12.))
                .bg(gpui::white().opacity(0.15))
                .hover(|it| it.bg(gpui::white().opacity(0.25)))
                .into_any_element()
        })
    }

    fn trouble(&self, failed: Failed, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_gone = failed == Failed::Stopped;
        let says = if is_gone { "media.video.loadFailed" } else { "native.videoCantPlay" };
        let focus = own_focus("again".into(), window, cx).tab_stop(true);
        let again = is_gone.then(|| {
            div()
                .id("again")
                .role(Role::Button)
                .aria_label(cx.t("media.video.retry"))
                .track_focus(&focus)
                .relative()
                .h(px(32.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(9.))
                .rounded(px(6.))
                .bg(gpui::white().opacity(0.15))
                .hover(|it| it.bg(gpui::white().opacity(0.25)))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.has_started = true;
                    this.video.update(cx, |video, cx| video.play(cx));
                }))
                .child(under_pointer())
                .child(icon(icon::ROTATE_RIGHT).size(px(13.)).text_color(gpui::white()))
                .child(text(cx.t("media.video.retry")))
                .children(ring(&focus, 6., 0., window, cx))
        });
        let warns = colour(cx.colours().warning);
        div()
            .id("trouble")
            .role(Role::Alert)
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(RADIUS))
            .bg(gpui::black().opacity(0.72))
            .text_size(px(14.))
            .text_center()
            .child(icon(icon::TRIANGLE_EXCLAMATION).size(px(22.)).text_color(warns))
            .child(text(cx.t(says)))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .children(again)
                    .children(self.save_button(false, window, cx)),
            )
            .into_any_element()
    }
}

/// Over all of it, with what's in it in the middle.
fn middle() -> Div {
    div().absolute().inset_0().flex().items_center().justify_center()
}

/// A ring, of which `part` is lit from `from` on, in turns from the top.
fn circle(side: f32, width: f32, from: f32, part: f32) -> Div {
    let faint = div().absolute().inset_0().rounded_full().border(px(width));
    let lit = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let shade: Hsla = gpui::white();
            let away = px((side - width) / 2.);
            let at = |turn: f32| {
                let (sin, cos) = (turn * TAU).sin_cos();
                bounds.center() + point(away * sin, -away * cos)
            };
            let mut line = PathBuilder::stroke(px(width));
            line.move_to(at(from));
            // In parts: one whole turn would begin where it ends.
            let parts = 4;
            for step in 1..=parts {
                let to = at(from + part.min(1.) * step as f32 / parts as f32);
                line.arc_to(point(away, away), px(0.), false, true, to);
            }
            if part > 0.
                && let Ok(line) = line.build()
            {
                window.paint_path(line, shade);
            }
        },
    );
    div()
        .relative()
        .size(px(side))
        .child(faint.border_color(gpui::white().opacity(0.25)))
        .child(lit.absolute().inset_0())
}

fn waits(cx: &App) -> AnyElement {
    let turns = Animation::new(Duration::from_millis(800)).repeat();
    let ring = div().id("waits").role(Role::Status).aria_label(cx.t("media.video.loading"));
    let ring = match cx.reduce_motion() {
        true => ring.child(circle(40., 3., -0.125, 0.25)).into_any_element(),
        false => ring
            .with_animation("spins", turns, |it, at| it.child(circle(40., 3., at - 0.125, 0.25)))
            .into_any_element(),
    };
    middle().child(ring).into_any_element()
}

impl Render for Clip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_covered {
            if let Some(cover) = self.cover.clone().filter(|it| !it.read(cx).has_failed()) {
                return cover.into_any_element();
            }
            let show = cx.listener(|this, _: &ClickEvent, _, cx| {
                this.is_covered = false;
                cx.notify();
            });
            let place = self.frame(cx).child(Self::blank(cx));
            return cover(place, px(6.), &self.name, show, window, cx);
        }
        let status = self.video.read(cx).status();
        let poster = self.poster.clone().filter(|it| !it.read(cx).has_failed());
        let has_picture = self.video.read(cx).has_picture();
        let is_video_seen = has_picture && (self.has_started || poster.is_none());
        // Under the poster too: it takes the pictures, and says how large they're to be.
        let shown = div().absolute().inset_0().child(self.video.clone());
        let is_blank = poster.is_none() && !is_video_seen && !self.has_started;
        let over = match poster {
            _ if is_video_seen => None,
            Some(poster) => Some(div().absolute().inset_0().child(poster).into_any_element()),
            // Black, as what plays is.
            None if self.has_started => None,
            // Today's has a film there, of which its button leaves nothing to be seen.
            None => Some(Self::blank(cx).into_any_element()),
        };
        let this = cx.entity();
        let seen =
            canvas(move |_, _, cx| this.update(cx, |this, cx| this.see(cx)), |_, (), _, _| {});
        let is_new = !self.has_started && status.failed.is_none();
        let focus = own_focus("video".into(), window, cx);
        self.frame(cx)
            .id("video")
            .group("video")
            .track_focus(&focus)
            .on_key_down(cx.listener(Self::key))
            // It would show round a blank one's corners.
            .when(!is_blank, |it| it.bg(gpui::black()))
            .text_color(gpui::white())
            .child(seen.absolute().size_0())
            .child(shown)
            .children(over)
            .child(
                div()
                    .id("surface")
                    .absolute()
                    .inset_0()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle(cx))),
            )
            .when(is_new, |it| {
                it.child(self.play_button(window, cx))
                    .child(self.badge(cx))
                    .children(self.save_button(true, window, cx))
            })
            .when(status.waiting, |it| it.child(waits(cx)))
            .children(status.failed.map(|failed| self.trouble(failed, window, cx)))
            .children(ring(&focus, RADIUS, 0., window, cx))
            .into_any_element()
    }
}
