//! Pictures from other sites, under messages (`LinkMedia.jsx`, `SiteMediaGate.jsx`): fetched once they're seen, unless
//! Settings → Privacy has them wait until somebody asks for one, as its site learns who does.

mod decode;
mod files;

use std::time::Instant;

use futures::StreamExt;
use gpui::{
    AnyElement, App, AsyncApp, Context, Div, EventEmitter, ObjectFit, Pixels, Render, Role,
    StyledImage, Task, WeakEntity, Window, canvas, div, img, prelude::*, px,
};
use voicaw_client::chat::{file_name, site};
use voicaw_client::encryption::Media;

use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::look::Looks;
use crate::ui::{colour, icon, text, tip, under_pointer};
use decode::{Drawn, Extent, Opened, fit};
pub use files::keep;

/// How it's shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// By itself. It can be opened.
    Alone,
    /// Across a card.
    Wide,
    /// In a card's corner.
    Small,
    /// All over what it's in, without its edges if they don't fit.
    Over,
}

impl Shape {
    /// What it has at most.
    fn room(self) -> (f32, f32) {
        match self {
            Self::Alone => (420., 360.),
            Self::Wide => (520., 300.),
            Self::Small => (80., 80.),
            Self::Over => (500., 500.),
        }
    }

    fn radius(self) -> Pixels {
        px(match self {
            Self::Alone => 6.,
            Self::Wide | Self::Small => 4.,
            Self::Over => 0.,
        })
    }
}

enum State {
    Waiting,
    Loading(Task<()>),
    /// `playing`: if it moves. None once nobody saw it for a frame: it starts again when they do.
    Shown {
        drawn: Drawn,
        playing: Option<Task<()>>,
        moves: bool,
    },
    Failed,
}

/// It was asked for, to be looked at by itself.
pub struct Chosen;

pub struct PictureView {
    file: Media,
    /// What it's called.
    name: String,
    shape: Shape,
    state: State,
    /// What it's made for, in the screen's pixels.
    room: Extent,
    /// Since the last frame of one that moves.
    is_seen: bool,
}

impl EventEmitter<Chosen> for PictureView {}

impl PictureView {
    /// `link`: what's in the message.
    pub fn new(file: Media, link: &str, shape: Shape, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.forget(cx)).detach();
        let (state, name) = (State::Waiting, file_name(link));
        Self { file, name, shape, state, room: (0, 0), is_seen: false }
    }

    pub fn is_of(&self, file: &Media, shape: Shape) -> bool {
        self.file == *file && self.shape == shape
    }

    /// The graphics card would hold it for a while longer.
    fn forget(&mut self, cx: &mut App) {
        if let State::Shown { drawn, .. } = std::mem::replace(&mut self.state, State::Waiting) {
            cx.drop_image(drawn.image, None);
        }
    }

    fn may_load(&self, cx: &App) -> bool {
        cx.settings().privacy.link_pictures || files::is_wanted(&self.file.url, cx)
    }

    /// It's seen just now.
    fn see(&mut self, density: f32, cx: &mut Context<Self>) {
        self.is_seen = true;
        let (width, height) = self.shape.room();
        let room = ((width * density).ceil() as u32, (height * density).ceil() as u32);
        // Another screen has other pixels.
        let is_other = std::mem::replace(&mut self.room, room) != room;
        match &mut self.state {
            State::Waiting => self.state = State::Loading(self.load(cx)),
            State::Loading(_) if is_other => self.state = State::Loading(self.load(cx)),
            State::Shown { playing, moves, .. } => {
                if is_other || *moves && playing.is_none() {
                    // What's there stays until it's made.
                    let load = self.load(cx);
                    if let State::Shown { playing, .. } = &mut self.state {
                        *playing = Some(load);
                    }
                }
            }
            State::Loading(_) | State::Failed => {}
        }
    }

    fn load(&self, cx: &mut Context<Self>) -> Task<()> {
        let coming = files::file(&self.file.url, cx);
        let room = self.room;
        cx.spawn(async move |this, cx| {
            let file = coming.await;
            let opened = file
                .clone()
                .map(|file| cx.background_spawn(async move { decode::open(&file, room) }));
            let opened = match opened {
                Some(opened) => opened.await,
                None => None,
            };
            match (opened, file) {
                (Some(Opened::Still(drawn)), _) => {
                    let _ = this.update(cx, |this, cx| this.show(drawn, false, cx));
                }
                (Some(Opened::Moves), Some(file)) => {
                    Self::play(decode::play(file, room), this, cx).await
                }
                _ => {
                    let _ = this.update(cx, |this, cx| {
                        this.forget(cx);
                        this.state = State::Failed;
                        cx.notify();
                    });
                }
            }
        })
    }

    async fn play(
        mut frames: impl StreamExt<Item = (Drawn, std::time::Duration)> + Unpin,
        this: WeakEntity<Self>,
        cx: &mut AsyncApp,
    ) {
        let mut due = Instant::now();
        while let Some((drawn, lasts)) = frames.next().await {
            let wait = due.saturating_duration_since(Instant::now());
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            // Not hurried after it was held up.
            due = Instant::now().max(due) + lasts;
            let goes_on = this.update(cx, |this, cx| {
                this.show(drawn, true, cx);
                std::mem::take(&mut this.is_seen)
            });
            match goes_on {
                Ok(true) => {}
                Ok(false) => {
                    let _ = this.update(cx, |this, _| {
                        if let State::Shown { playing, .. } = &mut this.state {
                            *playing = None;
                        }
                    });
                    return;
                }
                Err(_) => return,
            }
        }
    }

    fn show(&mut self, new: Drawn, moves: bool, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.state, State::Waiting);
        let playing = match before {
            State::Shown { drawn, playing, .. } => {
                cx.drop_image(drawn.image, None);
                playing
            }
            State::Loading(task) => Some(task),
            State::Waiting | State::Failed => None,
        };
        self.state = State::Shown { drawn: new, playing, moves };
        cx.notify();
    }

    fn natural(&self) -> Option<Extent> {
        match &self.state {
            State::Shown { drawn, .. } => Some(drawn.natural),
            _ => self.file.width.zip(self.file.height),
        }
    }

    /// As large as it is, or is going to be. None if that isn't known yet.
    fn place(&self) -> Option<Div> {
        let natural = match self.shape {
            Shape::Over => return Some(div().size_full()),
            // What its message says stays, so that nothing moves.
            Shape::Alone => self.file.width.zip(self.file.height).or_else(|| self.natural()),
            Shape::Wide | Shape::Small => self.natural(),
        }?;
        let ratio = natural.0 as f32 / natural.1 as f32;
        let (width, height) = fit(natural, self.shape.room());
        Some(match self.shape {
            // Whatever there is, or as wide as makes it as high as it may be.
            Shape::Wide => div().w_full().max_w(px(300. * ratio)).aspect_ratio(ratio),
            Shape::Small => div().flex_none().w(px(width)).h(px(height)),
            Shape::Alone | Shape::Over => div().w(px(width)).max_w_full().aspect_ratio(ratio),
        })
    }

    /// Whose it is, and what gets it.
    fn gate(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let site = site(&self.file.url);
        let label = cx.t_with("media.links.pictureFrom", &[("site", &site)]);
        let ask = cx.t_with("media.links.showPicture", &[("site", &site)]);
        let show = cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
            files::want(&this.file.url, cx);
            cx.notify();
        });
        if self.shape == Shape::Small {
            let focus = own_focus("show".into(), window, cx).tab_stop(true);
            return div()
                .id("show")
                .role(Role::Button)
                .aria_label(ask)
                .track_focus(&focus)
                .relative()
                .flex_none()
                .self_stretch()
                .w(px(43.))
                .min_h(px(27.))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(colour(colours.border_dark))
                .rounded(self.shape.radius())
                .bg(colour(colours.bg_subtle))
                .text_color(colour(colours.fg_muted))
                .group("show")
                .cursor_pointer()
                .tooltip(tip(label))
                .on_click(show)
                .child(under_pointer())
                .child(
                    icon(icon::IMAGE)
                        .size(px(24.))
                        .text_color(colour(colours.fg_muted))
                        .group_hover("show", |it| it.text_color(colour(colours.fg))),
                )
                .children(ring(&focus, 4., 1., window, cx))
                .into_any_element();
        }
        let known = Some(self.shape).filter(|it| *it == Shape::Alone).and_then(|_| self.place());
        let place = known.unwrap_or_else(|| div().w(px(240.)).max_w_full().aspect_ratio(16. / 9.));
        let button = Button::new("show", cx.t("media.attachment.show")).kind(Kind::Secondary);
        place
            .min_h(px(96.))
            .my(px(4.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(6.))
            .bg(colour(colours.bg_subtle))
            .text_size(px(13.))
            .text_color(colour(colours.fg_muted))
            .child(div().max_w_full().px(px(8.)).truncate().child(text(label)))
            .child(button.size(Size::Normal).on_press(show))
            .into_any_element()
    }
}

impl Render for PictureView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_gated = !self.may_load(cx);
        if is_gated && self.shape != Shape::Over {
            return self.gate(window, cx);
        }
        // When it's really drawn, not only measured for how high its message is.
        let this = cx.entity();
        let see = move |_, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.see(window.scale_factor(), cx));
        };
        let seen = canvas(see, |_, (), _, _| {}).absolute().size_0();
        let seen = div().relative().when(!is_gated, |it| it.child(seen));
        if matches!(self.state, State::Failed) {
            return div().into_any_element();
        }
        let Some(place) = self.place() else {
            return seen.into_any_element();
        };
        let fits = if self.shape == Shape::Over { ObjectFit::Cover } else { ObjectFit::Contain };
        let picture = match &self.state {
            State::Shown { drawn, .. } => Some(
                img(drawn.image.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(self.shape.radius())
                    .object_fit(fits),
            ),
            _ => None,
        };
        let place = place.relative().child(seen.absolute()).children(picture);
        if self.shape != Shape::Alone {
            return place.into_any_element();
        }
        let focus = own_focus("picture".into(), window, cx).tab_stop(true);
        let ring = ring(&focus, 6., 0., window, cx);
        place
            .id("picture")
            .role(Role::Button)
            .aria_label(self.name.clone())
            .track_focus(&focus)
            .my(px(4.))
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Chosen)))
            .children(ring)
            .into_any_element()
    }
}
