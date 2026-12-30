//! A video in a message (`VideoPlayer.jsx`): its poster with a play button, how long and large it is and a button that saves
//! it, and played where it is. Nothing but the poster is fetched before that, or of another site's its first picture.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, Render, Role, SharedString,
    Window, canvas, div, prelude::*, px,
};
use voicaw_client::attachment::{Address, Store, Stored};
use voicaw_client::chat::file_name;
use voicaw_client::encryption::Media;
use voicaw_client::outside::Outside;
use voicaw_client::theme::{Colour, DURATION_BASE};
use voicaw_video::Error;

use crate::assets::icon;
use crate::button::own_focus;
use crate::downloads;
use crate::film::{Film, Where, blank, middle};
use crate::look::Looks;
use crate::pictures::{Picture, PictureView, Shape, Source, cover};
use crate::ui::{Moves, colour, falls, icon, moving, text};
use crate::video::{self, Opens};
use crate::voice::{clock, tabular};

const MOST: (f32, f32) = (420., 360.);
const RADIUS: f32 = 8.;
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
    /// While it's a spoiler nobody has looked at: what's under the cover, if there's anything.
    cover: Option<Entity<PictureView>>,
    is_covered: bool,
    film: Entity<Film>,
    /// Its first picture was asked for.
    has_peeked: bool,
    is_over_play: bool,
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
        let mut this = Self::new(Place::Stored(of.clone()), name.clone(), of.shape, small, cx);
        this.is_covered = of.is_spoiler;
        if of.is_spoiler && of.poster.is_some() {
            // As large as the video, whatever its poster is.
            let size = Some(of.shape.unwrap_or((MOST.0 as u32, MOST.0 as u32 * 9 / 16)));
            let source = Source::Stored(Stored::Small(of.clone()));
            let of = Picture { source, size, name, is_spoiler: true };
            let view = cx.new(|cx| PictureView::new(of, Shape::Alone, cx));
            cx.observe(&view, |this, view, cx| {
                this.is_covered &= view.read(cx).is_covered();
                cx.notify();
            })
            .detach();
            this.cover = Some(view);
        }
        this.film.update(cx, |film, cx| film.stored(of, cx));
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
        let poster = poster.map(|source| {
            let of = Picture { source, size: shape, name: name.clone(), is_spoiler: false };
            cx.new(|cx| PictureView::new(of, Shape::Within, cx))
        });
        let film = cx.new(|cx| Film::new(opens, name.clone(), poster, RADIUS, cx));
        cx.observe(&film, |_, _, cx| cx.notify()).detach();
        let (cover, is_covered, has_peeked, is_over_play) = (None, false, false, false);
        Self { place, name, shape, cover, is_covered, film, has_peeked, is_over_play }
    }

    pub fn is_of_site(&self, url: &str) -> bool {
        matches!(&self.place, Place::Site(it) if it == url)
    }

    /// It's seen just now. Another site's shows how it begins, unless Settings → Privacy says to ask first.
    fn see(&mut self, cx: &mut Context<Self>) {
        let is_its = matches!(self.place, Place::Site(_)) && cx.settings().privacy.link_pictures;
        if is_its && !self.is_covered && !self.has_peeked {
            self.has_peeked = true;
            self.film.update(cx, Film::peek);
        }
    }

    /// As large as it is, or 16 to 9 until that's known.
    fn frame(&self, cx: &App) -> Div {
        let about = self.film.read(cx).status(cx).about.and_then(|about| about.picture);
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
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.film.update(cx, |film, cx| film.toggle(window, cx));
            }))
            .child(icon(icon::PLAY).size(px(22. * side / 56.)).text_color(gpui::white()));
        middle().child(button).into_any_element()
    }

    /// How long and large it is.
    fn badge(&self, cx: &App) -> Div {
        let length = Some(self.film.read(cx).length(cx)).filter(|it| *it > 0.);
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
            let place = self.frame(cx).child(blank(RADIUS, cx));
            return cover(place, px(6.), &self.name, show, window, cx);
        }
        let film = self.film.read(cx);
        if film.is_away() {
            return self.frame(cx).bg(gpui::black()).into_any_element();
        }
        let is_new = !film.has_started() && film.status(cx).failed.is_none();
        let this = cx.entity();
        let seen =
            canvas(move |_, _, cx| this.update(cx, |this, cx| this.see(cx)), |_, (), _, _| {});
        self.frame(cx)
            .id("video")
            .group("video")
            .text_color(gpui::white())
            // From its buttons, which aren't the film's yet.
            .on_key_down(cx.listener(|this, event, window, cx| {
                this.film.update(cx, |film, cx| film.key(event, window, cx));
            }))
            .child(seen.absolute().size_0())
            .child(self.film.clone())
            .when(is_new, |it| {
                let film = self.film.clone();
                let save = film.update(cx, |film, cx| film.save_button(Where::Corner, window, cx));
                it.child(self.play_button(window, cx)).child(self.badge(cx)).children(save)
            })
            .into_any_element()
    }
}
