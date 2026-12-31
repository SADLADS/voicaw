//! Pictures in messages: files of theirs, and other sites' (`Attachment.jsx`, `LinkMedia.jsx`, `SiteMediaGate.jsx`).
//! They're fetched once they're seen, but another site's waits until somebody asks for it if Settings → Privacy says
//! so, as the site learns who does. Spoilers are covered (`MediaCover.jsx`).

pub(crate) mod decode;
mod files;
mod small;

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AsyncApp, Context, Div, EventEmitter, MouseButton,
    MouseDownEvent, ObjectFit, Pixels, Point, Render, Role, SharedString, StyledImage, Task,
    WeakEntity, Window, canvas, div, img, prelude::*, px,
};
use voicaw_client::attachment::Stored;
use voicaw_client::chat::{file_name, site};
use voicaw_client::encryption::Media;

use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::look::Looks;
use crate::spaced::spaced;
use crate::ui::{colour, ease, falls, icon, text, tip, under_pointer};
pub use decode::still;
use decode::{Drawn, Extent, Opened, fit};
pub use files::{Source, file, keep, keep_sent, want};
pub use small::{Emoji, Small, forget_small, small};

/// How it's shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// By itself. It can be opened.
    Alone,
    /// Likewise, sent by a bot.
    Sent,
    /// Across a card.
    Wide,
    /// In a card's corner.
    Small,
    /// As the front of a book, without its edges if they don't fit.
    Book,
    /// All over what it's in, likewise.
    Over,
    /// All over what it's in, with nothing left out.
    Within,
    /// One of the GIFs to pick from.
    Picked,
    /// All over one of the tray's.
    Tile,
    /// The same, blurred.
    Veiled,
    /// All over one of the small ones under the viewer.
    Strip,
    /// The same, beside what a search found.
    Found,
}

/// How wide and high a picture in the tray is.
pub const TILE: f32 = 94.;

impl Shape {
    /// What it has at most.
    fn room(self) -> (f32, f32) {
        match self {
            Self::Alone => (420., 360.),
            Self::Sent => (400., 300.),
            Self::Wide => (520., 300.),
            Self::Small => (80., 80.),
            // As wide as it is, however high.
            Self::Book => (BOOK, BOOK * 8.),
            Self::Over => (500., 500.),
            Self::Within => (420., 360.),
            // As wide as its column, however high.
            Self::Picked => (200., 800.),
            // What's as long as four of them is still sharp.
            Self::Tile | Self::Veiled => (TILE * 4., TILE * 4.),
            Self::Strip => (208., 208.),
            Self::Found => (80., 80.),
        }
    }

    /// How large one is drawn.
    fn size(self, natural: Extent) -> (f32, f32) {
        match self {
            Self::Book => (BOOK, BOOK * natural.1 as f32 / natural.0 as f32),
            _ => fit(natural, self.room()),
        }
    }

    /// It can be opened.
    fn opens(self) -> bool {
        matches!(self, Self::Alone | Self::Sent)
    }

    /// It's a picture in a message, whatever it's for there.
    fn has_menu(self) -> bool {
        self.opens() || matches!(self, Self::Wide | Self::Small | Self::Book | Self::Over)
    }

    /// It has no place of its own.
    fn is_filling(self) -> bool {
        matches!(
            self,
            Self::Over | Self::Within | Self::Picked | Self::Tile | Self::Veiled | Self::Strip
        )
    }

    fn radius(self) -> Pixels {
        px(match self {
            Self::Alone | Self::Picked => 6.,
            Self::Sent | Self::Wide | Self::Small | Self::Book | Self::Found => 4.,
            Self::Over => 0.,
            // Inside its edge.
            Self::Strip => 6.,
            Self::Tile | Self::Veiled => 5.,
            // A video's.
            Self::Within => 8.,
        })
    }
}

const BOOK: f32 = 72.;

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

/// One to be shown.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub source: Source,
    /// If its message says.
    pub size: Option<Extent>,
    pub name: SharedString,
    pub is_spoiler: bool,
}

impl Picture {
    /// Another site's. `link`: what's in the message.
    pub fn of_site(file: Media, link: &str) -> Self {
        let size = file.width.zip(file.height);
        let name = file_name(link).into();
        Self { source: Source::Site(file.url), size, name, is_spoiler: false }
    }
}

/// One to look at by itself.
#[derive(Debug, PartialEq)]
pub struct Shot {
    /// All of it.
    pub source: Source,
    /// Its smaller picture, if it has one.
    pub small: Option<Source>,
    pub name: SharedString,
    /// Of its file.
    pub size: Option<u64>,
    pub extent: Option<Extent>,
}

impl Shot {
    /// Where anybody can have it.
    pub fn link(&self) -> Option<&str> {
        match &self.source {
            Source::Site(url) | Source::Gif(url) | Source::Stored(Stored::Plain(url)) => Some(url),
            Source::Stored(Stored::File(of)) if of.is_plain => Some(&of.url),
            Source::Stored(_) => None,
        }
    }

    /// What an encrypted one's called where it's stored, which tells nothing of what opens it.
    pub fn stored_as(&self) -> Option<&str> {
        let Source::Stored(Stored::File(of)) = &self.source else { return None };
        if of.is_plain || of.here.is_some() {
            return None;
        }
        of.url.split(['?', '#']).next()?.rsplit('/').next().filter(|name| !name.is_empty())
    }
}

/// Those that are looked at one after the other, and with which it begins.
#[derive(Debug, PartialEq)]
pub struct Gallery {
    pub shots: Vec<Arc<Shot>>,
    pub at: usize,
}

/// What somebody wants with it.
pub enum Chosen {
    /// To look at it by itself.
    Look,
    /// Its menu, there.
    Menu(Point<Pixels>),
}

pub struct PictureView {
    of: Picture,
    /// Until somebody asks what's under it.
    is_covered: bool,
    /// What's there isn't what's to be shown any more.
    is_past: bool,
    shape: Shape,
    state: State,
    /// What it's made for, in the screen's pixels.
    room: Extent,
    /// Since the last frame of one that moves.
    is_seen: bool,
    /// What the site's called that a GIF comes from, if that isn't Klipy.
    site: Option<SharedString>,
}

impl EventEmitter<Chosen> for PictureView {}

impl PictureView {
    pub fn new(of: Picture, shape: Shape, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.forget(cx)).detach();
        let (is_covered, state) = (of.is_spoiler, State::Waiting);
        let (room, is_seen, site) = ((0, 0), false, None);
        Self { of, is_covered, is_past: false, shape, state, room, is_seen, site }
    }

    pub fn from(self, site: Option<String>) -> Self {
        Self { site: site.map(Into::into), ..self }
    }

    pub fn of(&self) -> &Picture {
        &self.of
    }

    pub fn is_of(&self, of: &Picture, shape: Shape) -> bool {
        self.of == *of && self.shape == shape
    }

    /// Likewise, whatever's found out about the same file meanwhile.
    pub fn is_like(&self, of: &Picture, shape: Shape) -> bool {
        self.of.source.is_same(&of.source) && self.shape == shape
    }

    pub fn is_covered(&self) -> bool {
        self.is_covered
    }

    /// Nothing's before it.
    pub fn is_open(&self, cx: &App) -> bool {
        !self.is_covered && !self.has_failed() && self.may_load(cx)
    }

    pub fn is_shown(&self) -> bool {
        matches!(self.state, State::Shown { .. })
    }

    /// To be looked at by itself.
    pub fn shot(&self) -> Shot {
        let whole = self.of.source.instead();
        let small = whole.is_some().then(|| self.of.source.clone());
        let source = whole.unwrap_or_else(|| self.of.source.clone());
        let size = match &source {
            Source::Stored(Stored::File(of)) => of.size,
            _ => None,
        };
        Shot { source, small, name: self.of.name.clone(), size, extent: self.of.size }
    }

    pub fn has_failed(&self) -> bool {
        matches!(self.state, State::Failed)
    }

    /// The graphics card would hold it for a while longer.
    fn forget(&mut self, cx: &mut App) {
        if let State::Shown { drawn, .. } = std::mem::replace(&mut self.state, State::Waiting) {
            cx.drop_image(drawn.image, None);
        }
    }

    fn may_load(&self, cx: &App) -> bool {
        let privacy = &cx.settings().privacy;
        match &self.of.source {
            Source::Stored(_) => true,
            Source::Gif(_) => privacy.gifs || files::is_wanted(&self.of.source, cx),
            Source::Site(_) => privacy.link_pictures || files::is_wanted(&self.of.source, cx),
        }
    }

    /// It's seen just now.
    fn see(&mut self, density: f32, cx: &mut Context<Self>) {
        self.is_seen = true;
        let (width, height) = self.shape.room();
        let room = ((width * density).ceil() as u32, (height * density).ceil() as u32);
        // Another screen has other pixels.
        let is_other =
            (std::mem::replace(&mut self.room, room) != room) | std::mem::take(&mut self.is_past);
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
        let coming = file(&self.of.source, cx);
        let instead = self.of.source.instead();
        let (room, shape, is_covered) = (self.room, self.shape, self.is_covered);
        let open = move |file: Arc<Vec<u8>>| match is_covered {
            _ if shape == Shape::Veiled => {
                decode::veiled(&file, room.0 as f32 / shape.room().0).map(Opened::Still)
            }
            true => decode::covered(&file, |natural| shape.size(natural)).map(Opened::Still),
            false => decode::open(&file, room),
        };
        cx.spawn(async move |this, cx| {
            let opened = async |file: Option<Arc<Vec<u8>>>, cx: &mut AsyncApp| {
                let file = file?;
                let from = file.clone();
                let opened = cx.background_executor().spawn(async move { open(from) }).await?;
                Some((opened, file))
            };
            let mut found = opened(coming.await, cx).await;
            if let Some(instead) = instead.filter(|_| found.is_none()) {
                let coming = cx.update(|cx| file(&instead, cx));
                found = opened(coming.await, cx).await;
            }
            match found {
                Some((Opened::Still(drawn), _)) => {
                    let _ = this.update(cx, |this, cx| this.show(drawn, false, cx));
                }
                Some((Opened::Moves, file)) => Self::play(decode::play(file, room), this, cx).await,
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
        frames: impl StreamExt<Item = (Drawn, Duration)> + Unpin,
        this: WeakEntity<Self>,
        cx: &mut AsyncApp,
    ) {
        let show = |drawn, cx: &mut AsyncApp| {
            let goes_on = this.update(cx, |this, cx| {
                this.show(drawn, true, cx);
                let is_seen = std::mem::take(&mut this.is_seen);
                if let State::Shown { playing, .. } = &mut this.state
                    && !is_seen
                {
                    *playing = None;
                }
                is_seen
            });
            goes_on.unwrap_or(false)
        };
        decode::follow(frames, show, cx).await;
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
            _ => self.of.size,
        }
    }

    /// Of the same shape as what it's in, or nearly.
    fn is_as_wide(&self) -> bool {
        let ratio = |(width, height): Extent| width as f32 / height.max(1) as f32;
        let both = self.of.size.zip(self.natural());
        both.is_some_and(|(it, natural)| (ratio(natural) / ratio(it) - 1.).abs() < 0.03)
    }

    /// As large as it is, or is going to be. None if that isn't known yet.
    fn place(&self) -> Option<Div> {
        let natural = match self.shape {
            Shape::Over
            | Shape::Within
            | Shape::Picked
            | Shape::Tile
            | Shape::Veiled
            | Shape::Strip
            | Shape::Found => {
                return Some(div().size_full());
            }
            // What its message says stays, so that nothing moves.
            Shape::Alone | Shape::Sent | Shape::Book => self.of.size.or_else(|| self.natural()),
            Shape::Wide | Shape::Small => self.natural(),
        };
        // As the front of most books is.
        let natural = natural.or((self.shape == Shape::Book).then_some((2, 3)))?;
        let ratio = natural.0 as f32 / natural.1 as f32;
        let (width, height) = self.shape.size(natural);
        Some(match self.shape {
            // Whatever there is, or as wide as makes it as high as it may be.
            Shape::Wide => div().w_full().max_w(px(300. * ratio)).aspect_ratio(ratio),
            Shape::Small | Shape::Book => div().flex_none().w(px(width)).h(px(height)),
            Shape::Alone
            | Shape::Sent
            | Shape::Over
            | Shape::Within
            | Shape::Picked
            | Shape::Tile
            | Shape::Veiled
            | Shape::Strip
            | Shape::Found => div().w(px(width)).max_w_full().aspect_ratio(ratio),
        })
    }

    /// Whose it is, and what gets it.
    fn gate(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let (label, ask) = match &self.of.source {
            Source::Site(address) => {
                let site = site(address);
                let label = cx.t_with("media.links.pictureFrom", &[("site", &site)]);
                (label, cx.t_with("media.links.showPicture", &[("site", &site)]))
            }
            _ => {
                let from = self.site.as_ref().map_or_else(
                    || cx.t("media.attachment.gifFromKlipy"),
                    |site| cx.t_with("media.attachment.gifFromSite", &[("site", site)]),
                );
                (from, cx.t("media.attachment.showGif"))
            }
        };
        let show = cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
            files::want(&this.of.source, cx);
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
        let known = Some(self.shape).filter(|it| it.opens()).and_then(|_| self.place());
        let place = known.unwrap_or_else(|| div().w(px(240.)).max_w_full().aspect_ratio(16. / 9.));
        let button =
            Button::new("show", cx.t("media.attachment.show")).kind(Kind::Secondary).called("show");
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

impl PictureView {
    fn covered(&self, place: Div, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let show = cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
            (this.is_covered, this.is_past) = (false, true);
            cx.notify();
        });
        cover(place, self.shape.radius(), &self.of.name, show, window, cx)
    }
}

/// `place` with a cover over it, which shows what's called `name` when it's pressed.
pub fn cover(
    place: Div,
    radius: Pixels,
    name: &str,
    show: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let label = cx.t("media.cover.spoiler");
    let values: [(&str, &dyn std::fmt::Display); 2] = [("label", &label), ("name", &name)];
    let says = cx.t_with("media.cover.reveal", &values);
    let focus = own_focus("cover".into(), window, cx).tab_stop(true);
    let words = div()
        .text_size(px(15.))
        .line_height(px(22.5))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(gpui::white())
        .child(spaced(label.to_uppercase(), px(0.75)));
    let cover = div()
        .id("cover")
        .role(Role::Button)
        .aria_label(says)
        .track_focus(&focus)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(radius)
        .bg(gpui::black().opacity(0.25))
        .hover(|it| it.bg(gpui::black().opacity(0.1)))
        .cursor_pointer()
        .on_click(show)
        .child(under_pointer())
        .child(words)
        .children(ring(&focus, 6., 0., window, cx));
    let place = place.rounded(radius).bg(colour(cx.colours().bg_elevated));
    place.child(cover).into_any_element()
}

impl Render for PictureView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_gated = !self.may_load(cx);
        if is_gated && !self.shape.is_filling() {
            return self.gate(window, cx);
        }
        // When it's really drawn, not only measured for how high its message is.
        let this = cx.entity();
        let see = move |_, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.see(window.scale_factor(), cx));
        };
        let seen = canvas(see, |_, (), _, _| {}).absolute().size_0();
        let seen = div().relative().when(!is_gated, |it| it.child(seen));
        if self.has_failed() {
            return div().into_any_element();
        }
        let colours = cx.colours();
        // One of theirs has its place before it's there.
        let is_coming = !self.of.source.is_outside() && !matches!(self.state, State::Shown { .. });
        let place = self.place().or_else(|| {
            let is_its = is_coming && self.shape.opens();
            is_its.then(|| div().w(px(240.)).max_w_full().h(px(160.)))
        });
        let Some(place) = place else {
            return seen.into_any_element();
        };
        let fits = match self.shape {
            // What's covered is as large as what it's of, more or less.
            _ if self.is_covered => ObjectFit::Fill,
            // No black hair beside one that's all but as wide or high.
            Shape::Within if self.is_as_wide() => ObjectFit::Cover,
            Shape::Over
            | Shape::Book
            | Shape::Picked
            | Shape::Tile
            | Shape::Veiled
            | Shape::Strip
            | Shape::Found => ObjectFit::Cover,
            _ => ObjectFit::Contain,
        };
        let radius = self.shape.radius();
        let picture = match &self.state {
            State::Shown { drawn, .. } => Some(
                img(drawn.image.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(radius)
                    .object_fit(fits),
            ),
            _ => None,
        };
        let place = place.relative().child(seen.absolute());
        let place = match self.shape {
            Shape::Alone => place.my(px(4.)),
            Shape::Book => {
                let shadow =
                    [(1., 2.), (2., 8.)].map(|(down, blur)| falls(colours.shadow, down, blur));
                place.rounded(radius).bg(colour(colours.bg_subtle)).shadow(shadow.into())
            }
            _ => place,
        };
        if is_coming && self.shape.opens() {
            let says = cx.t_with("media.attachment.loading", &[("name", &self.of.name)]);
            let pulse = Animation::new(Duration::from_millis(1200)).repeat().with_easing(|time| {
                // To the middle and back.
                let there = 1. - (time * 2. - 1.).abs();
                ease([0.42, 0., 0.58, 1.], there)
            });
            let behind = div().absolute().inset_0().rounded(radius).bg(colour(colours.bg_elevated));
            let behind = match cx.reduce_motion() {
                true => behind.into_any_element(),
                false => behind
                    .with_animation("pulse", pulse, |it, at| it.opacity(1. - 0.5 * at))
                    .into_any_element(),
            };
            let place = place.id("coming").role(Role::Image).aria_label(says);
            return place.child(behind).into_any_element();
        }
        if self.is_covered && !is_coming {
            return self.covered(place.children(picture), window, cx);
        }
        // The message has a menu of its own.
        let menu = cx.listener(|_, event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            cx.emit(Chosen::Menu(event.position));
        });
        let place = place.children(picture);
        let place =
            place.when(self.shape.has_menu(), |it| it.on_mouse_down(MouseButton::Right, menu));
        if !self.shape.opens() {
            return place.into_any_element();
        }
        let focus = own_focus("picture".into(), window, cx).tab_stop(true);
        let ring = ring(&focus, self.shape.radius().into(), 0., window, cx);
        place
            .id("picture")
            .role(Role::Button)
            .aria_label(self.of.name.clone())
            .track_focus(&focus)
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Chosen::Look)))
            .children(ring)
            .into_any_element()
    }
}
