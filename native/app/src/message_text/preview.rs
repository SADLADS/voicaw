//! What's under a message for the links in it (`MessageEmbeds.jsx`, `UrlPreviews.jsx`). A card's words are lines of the
//! message: selected, copied and spoken with it.

use std::sync::Arc;

use gpui::{
    AnyElement, AnyView, Context, Div, Entity, EventEmitter, FontWeight, Render, Role, Window, div,
    prelude::*, px,
};
use voicaw_client::chat::Preview;
use voicaw_client::encryption::{Embed, Media};
use voicaw_client::formatted::Link;
use voicaw_client::theme::{Colour, Colours, RADIUS_LG};

use super::words::{Row, Target, Words};
use super::{Made, MessageText, Pressed, Texts};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clip::Clip;
use crate::look::Looks;
use crate::pictures::{Chosen, Picture, PictureView, Shape};
use crate::rich_text::Look;
use crate::ui::{colour, icon, text, tip, under_pointer};

pub(super) enum Shown {
    Card(Box<Card>),
    /// A picture by itself, or a video that's to be opened: the whole of it.
    Alone(AnyView, Kind),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Picture,
    Video,
    YouTube,
}

pub(super) struct Card {
    embed: Embed,
    link: Arc<Link>,
    /// Or a video.
    picture: Option<AnyView>,
    thumbnail: Option<Entity<PictureView>>,
}

/// One, ready to be drawn.
pub(super) enum Ready {
    Card {
        words: Vec<Made>,
        bar: Option<Colour>,
        picture: Option<AnyView>,
        thumbnail: Option<AnyView>,
    },
    Alone(AnyView, Kind),
}

/// As a page shows text: any room in it is one space.
fn in_one(text: &str) -> String {
    let words = text.split([' ', '\n', '\t', '\r']).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

impl Shown {
    pub fn ready(&self, texts: &Texts, colours: &Colours) -> Ready {
        match self {
            Self::Alone(view, kind) => Ready::Alone(view.clone(), *kind),
            Self::Card(card) => Ready::Card {
                words: card.words(texts, colours),
                bar: card.embed.colour.map(|it| Colour(it << 8 | 0xff)),
                picture: card.picture.clone(),
                thumbnail: card.thumbnail.clone().map(Into::into),
            },
        }
    }
}

impl Card {
    fn words(&self, texts: &Texts, colours: &Colours) -> Vec<Made> {
        let front = Look::plain(px(14.), colour(colours.fg));
        let small = Look::plain(px(12.), colour(colours.fg_muted));
        let link = Look {
            weight: FontWeight::BOLD,
            colour: colour(colours.link),
            underline: matches!(&texts.over, Some(Target::Link(over)) if Arc::ptr_eq(over, &self.link)),
            ..front
        };
        let Embed { site, title, description, .. } = &self.embed;
        let parts = [
            (site, small, 19.2, false),
            (title, link, 22.4, true),
            (description, front, 22.4, false),
        ];
        let mut made: Vec<Made> = Vec::new();
        for (part, look, line_height, is_link) in parts {
            let Some(part) = part else { continue };
            let mut row = Row::default();
            let range = row.add(&in_one(part), look);
            if is_link {
                row.targets.push((range, Target::Link(self.link.clone())));
            }
            let rows: Vec<Words> = vec![row.done(look, px(line_height))];
            let above = if made.is_empty() { 0. } else { 6. };
            made.push(Made::Lines { rows, margins: (above, 0.), heading: None, is_joined: true });
        }
        made
    }
}

impl MessageText {
    /// What's under it. Pictures that were there stay.
    pub fn set_previews(&mut self, previews: Vec<Preview>, cx: &mut Context<Self>) {
        let before = std::mem::take(&mut self.pictures);
        let mut pictures = Vec::new();
        let mut picture = |file: Media, link: &str, shape, cx: &mut Context<Self>| {
            let of = Picture::of_site(file, link);
            let is_it = |one: &&Entity<PictureView>| one.read(cx).is_of(&of, shape);
            let view = before.iter().find(is_it).cloned().unwrap_or_else(|| {
                let view = cx.new(|cx| PictureView::new(of, shape, cx));
                let link = link.to_owned();
                cx.subscribe(&view, move |this, _, _: &Chosen, cx| {
                    this.press(Target::Picture(link.clone()), false, cx);
                })
                .detach();
                view
            });
            pictures.push(view.clone());
            view
        };
        let videos_before = std::mem::take(&mut self.videos);
        let mut videos = Vec::new();
        let mut video =
            |file: Media, link: &str, poster: Option<String>, cx: &mut Context<Self>| {
                let is_it = |one: &&Entity<Clip>| one.read(cx).is_of_site(&file.url);
                let view = videos_before.iter().find(is_it).cloned();
                let view =
                    view.unwrap_or_else(|| cx.new(|cx| Clip::of_site(file, link, poster, cx)));
                videos.push(view.clone());
                view
            };
        let mut shown = Vec::with_capacity(previews.len());
        for preview in previews {
            shown.push(match preview {
                Preview::Card(mut embed) => {
                    let link = Arc::new(Link { address: embed.url.clone(), title: None });
                    let mut part = |file: Option<Media>, shape, cx: &mut _| {
                        file.map(|file| picture(file, &link.address, shape, cx))
                    };
                    // A video has the picture as its poster.
                    let film = embed.video.take().map(|mut file| {
                        let image = embed.image.take();
                        file.width = file.width.or(image.as_ref().and_then(|it| it.width));
                        file.height = file.height.or(image.as_ref().and_then(|it| it.height));
                        AnyView::from(video(file, &link.address, image.map(|it| it.url), cx))
                    });
                    let wide = part(embed.image.take(), Shape::Wide, cx);
                    let wide = film.or(wide.map(Into::into));
                    let small = part(embed.thumbnail.take(), Shape::Small, cx);
                    Shown::Card(Box::new(Card { embed, link, picture: wide, thumbnail: small }))
                }
                Preview::Picture { link, file } => {
                    Shown::Alone(picture(file, &link, Shape::Alone, cx).into(), Kind::Picture)
                }
                Preview::YouTube { id, link } => {
                    let file = Media {
                        url: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
                        width: None,
                        height: None,
                    };
                    let picture = picture(file, &link, Shape::Over, cx);
                    let link = Arc::new(Link { address: link, title: None });
                    let view = cx.new(|_| YouTube { link, picture });
                    cx.subscribe(&view, |this, _, Pressed(target), cx| {
                        this.press(target.clone(), true, cx);
                    })
                    .detach();
                    Shown::Alone(view.into(), Kind::YouTube)
                }
                Preview::Video { link, file } => {
                    Shown::Alone(video(file, &link, None, cx).into(), Kind::Video)
                }
                // Not made yet (E3).
                Preview::Invite(_) | Preview::Event { .. } => continue,
            });
        }
        (self.previews, self.pictures, self.videos) = (shown, pictures, videos);
        self.changed(cx);
    }

    /// `words`: its lines, drawn.
    pub(super) fn preview(&self, ready: &Ready, words: Option<Div>, cx: &Context<Self>) -> Div {
        let colours = cx.colours();
        let (bar, picture, thumbnail) = match ready {
            // As wide as a picture is, but not wider than there's room.
            Ready::Alone(view, _) => return div().w_full().child(view.clone()),
            Ready::Card { bar, picture, thumbnail, .. } => (bar, picture, thumbnail),
        };
        let has_words = matches!(ready, Ready::Card { words, .. } if !words.is_empty());
        let body = div().flex_1().min_w_0().children(words).children(
            picture.clone().map(|it| div().when(has_words, |it| it.pt(px(6.))).child(it)),
        );
        // The bar goes round the card's corners, as its border there.
        div()
            .w_full()
            .max_w(px(520.))
            .flex()
            .items_start()
            .gap(px(16.))
            .pt(px(8.))
            .pr(px(16.))
            .pb(px(12.))
            .pl(px(12.))
            .border_l(px(4.))
            .border_color(colour(bar.unwrap_or(colours.border_light)))
            .rounded(px(4.))
            .bg(colour(colours.bg_card))
            .child(body)
            .children(thumbnail.clone().map(|it| {
                div().flex_none().self_stretch().max_h(px(80.)).flex().items_center().child(it)
            }))
    }
}

/// A video there. There's no browser in this app to play it in: it opens in theirs.
struct YouTube {
    link: Arc<Link>,
    picture: Entity<PictureView>,
}

impl EventEmitter<Pressed> for YouTube {}

impl YouTube {
    fn mark(colours: &Colours) -> Div {
        div()
            .flex_none()
            .size(px(56.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(colour(colours.accent))
            .child(icon(icon::PLAY).size(px(20.)).text_color(colour(colours.on_accent)))
    }

    /// What's there while nothing is asked of YouTube.
    fn words(&self, cx: &Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let link = self.link.address.clone();
        let words = div()
            .min_w_0()
            .flex_1()
            .line_height(px(24.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(text(cx.t("media.youtube.video"))))
            .child(div().truncate().text_color(colour(colours.link)).child(text(link)))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.8))
                    .text_color(colour(colours.fg_muted))
                    .child(text(cx.t("media.youtube.openOnYouTube"))),
            );
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(16.))
            .p(px(16.))
            .child(Self::mark(colours))
            .child(words)
            .into_any_element()
    }
}

impl Render for YouTube {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let is_quiet = !cx.settings().privacy.youtube;
        let focus = own_focus("youtube".into(), window, cx).tab_stop(true);
        let open = cx.t("media.youtube.openOnYouTube");
        let inside = if is_quiet {
            self.words(cx)
        } else {
            let mark = div().absolute().inset_0().flex().items_center().justify_center();
            let mark = mark.child(Self::mark(colours));
            div().size_full().relative().child(self.picture.clone()).child(mark).into_any_element()
        };
        let ring = ring(&focus, RADIUS_LG, 1., window, cx);
        div()
            .id("youtube")
            .role(Role::Link)
            .aria_label(cx.t("media.youtube.video"))
            .track_focus(&focus)
            .relative()
            .w_full()
            .max_w(px(500.))
            .aspect_ratio(16. / 9.)
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.bg_subtle))
            .when(is_quiet, |it| it.border_1().border_color(colour(colours.border_dark)))
            .cursor_pointer()
            .tooltip(tip(open))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.emit(Pressed(Target::Link(this.link.clone())));
            }))
            .child(under_pointer())
            .child(inside)
            .children(ring)
    }
}
