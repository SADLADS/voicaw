//! What's under a message for the links in it (`MessageEmbeds.jsx`, `UrlPreviews.jsx`). A card's words are lines of the
//! message: selected, copied and spoken with it.

use std::sync::Arc;

use gpui::{
    AnyElement, AnyView, App, ClickEvent, Context, Div, Entity, EventEmitter, Focusable,
    FontWeight, Global, Render, Role, Window, div, prelude::*, px,
};
use voicaw_client::chat::Preview;
use voicaw_client::encryption::{Embed, Media};
use voicaw_client::formatted::Link;
use voicaw_client::theme::{Colour, Colours, RADIUS_LG};

use super::words::{Act, Row, Target, Words};
use super::{Made, MessageText, Pressed, Texts};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clip::Clip;
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{Chosen, Picture, PictureView, Shape, Shot, Source};
use crate::rich_text::Look;
use crate::ui::{colour, icon, text, tip, under_pointer};
use crate::web_player::{Told, WebPlayer};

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
pub(super) fn in_one(text: &str) -> String {
    let words = text.split([' ', '\n', '\t', '\r']).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

impl Shown {
    /// A link to a picture, if that's shown.
    pub fn shot(&self, cx: &App) -> Option<Shot> {
        let Self::Alone(view, Kind::Picture) = self else { return None };
        let view = view.clone().downcast::<PictureView>().ok()?;
        let picture = view.read(cx);
        picture.is_open(cx).then(|| picture.shot())
    }

    pub fn ready(&self, texts: &Texts, colours: &Colours) -> Ready {
        match self {
            Self::Alone(view, kind) => Ready::Alone(view.clone(), *kind),
            Self::Card(card) => Ready::Card {
                words: card.words(texts, colours),
                bar: card.embed.colour.map(Colour::solid),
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
    /// `is_only_gif`: its text is only the address of one.
    pub fn set_previews(
        &mut self,
        previews: Vec<Preview>,
        is_only_gif: bool,
        cx: &mut Context<Self>,
    ) {
        self.is_only_gif = is_only_gif;
        let before = std::mem::take(&mut self.pictures);
        let mut pictures = Vec::new();
        let mut place = |of: Picture, site: Option<String>, shape, cx: &mut Context<Self>| {
            let is_it = |one: &&Entity<PictureView>| one.read(cx).is_of(&of, shape);
            let view = before.iter().find(is_it).cloned().unwrap_or_else(|| {
                let view = cx.new(|cx| PictureView::new(of, shape, cx).from(site));
                cx.subscribe(&view, |this, view, chosen: &Chosen, cx| {
                    this.press(Target::of(chosen, &view, cx), false, cx);
                })
                .detach();
                view
            });
            pictures.push(view.clone());
            view
        };
        let of = self.of();
        let videos_before = std::mem::take(&mut self.videos);
        let mut videos = Vec::new();
        let mut video =
            |file: Media, link: &str, poster: Option<String>, cx: &mut Context<Self>| {
                let is_it = |one: &&Entity<Clip>| one.read(cx).is_of_site(&file.url);
                let view = videos_before.iter().find(is_it).cloned();
                let view = view.unwrap_or_else(|| {
                    cx.new(|cx| Clip::of_site(file, link, poster, of.clone(), cx))
                });
                videos.push(view.clone());
                view
            };
        let players_before = std::mem::take(&mut self.players);
        let mut players = Vec::new();
        let mut shown = Vec::with_capacity(previews.len());
        for preview in previews {
            shown.push(match preview {
                Preview::Card(mut embed) => {
                    let link = Arc::new(Link { address: embed.url.clone(), title: None });
                    let mut part = |file: Option<Media>, shape, cx: &mut _| {
                        file.map(|file| {
                            let of = Picture::of_site(file, &link.address);
                            place(of, None, shape, cx)
                        })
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
                    let of = Picture::of_site(file, &link);
                    Shown::Alone(place(of, None, Shape::Alone, cx).into(), Kind::Picture)
                }
                Preview::Gif { file, site } => {
                    let of = Picture {
                        size: file.width.zip(file.height),
                        source: Source::Gif(file.url),
                        name: cx.t("media.embeds.gif"),
                        is_spoiler: false,
                    };
                    Shown::Alone(place(of, site, Shape::Alone, cx).into(), Kind::Picture)
                }
                Preview::YouTube { id, link } => {
                    // One that plays goes on.
                    let is_it = |one: &&Entity<YouTube>| one.read(cx).id == id;
                    if let Some(view) = players_before.iter().find(is_it).cloned() {
                        players.push(view.clone());
                        shown.push(Shown::Alone(view.into(), Kind::YouTube));
                        continue;
                    }
                    let file = Media {
                        url: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
                        width: None,
                        height: None,
                    };
                    let of = Picture::of_site(file, &link);
                    let picture = place(of, None, Shape::Over, cx);
                    let link = Arc::new(Link { address: link, title: None });
                    let view = cx.new(|_| YouTube { id, link, picture, player: None });
                    cx.subscribe(&view, |this, _, Pressed(target), cx| {
                        this.press(target.clone(), true, cx);
                    })
                    .detach();
                    players.push(view.clone());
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
        self.players = players;
        self.changed(cx);
    }

    /// `words`: its lines, drawn.
    pub(super) fn preview(
        &self,
        ready: &Ready,
        (line, words): (usize, Option<Div>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colours = cx.colours();
        let (bar, picture, thumbnail) = match ready {
            // As wide as a picture is, but not wider than there's room.
            Ready::Alone(view, kind) => {
                let widest = (*kind == Kind::YouTube).then_some(500.);
                let at = view.entity_id().as_u64();
                return self.removable(div().child(view.clone()), (at, widest), window, cx);
            }
            Ready::Card { bar, picture, thumbnail, .. } => (bar, picture, thumbnail),
        };
        let has_words = matches!(ready, Ready::Card { words, .. } if !words.is_empty());
        let body = div().flex_1().min_w_0().children(words).children(
            picture.clone().map(|it| div().when(has_words, |it| it.pt(px(6.))).child(it)),
        );
        let card = frame(*bar, body, thumbnail.clone(), colours);
        self.removable(card, (line as u64, Some(520.)), window, cx)
    }

    pub fn set_removable(&mut self, is_removable: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.is_removable, is_removable) != is_removable {
            cx.notify();
        }
    }

    /// With an × beside it while it's under the pointer (`RemovableEmbed.jsx`). `at`: which of its message's it is.
    /// `widest`: None if it's as wide as what's in it.
    fn removable(
        &self,
        preview: Div,
        (at, widest): (u64, Option<f32>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.is_removable {
            return div().w_full().child(preview);
        }
        let id = ("remove-previews", at);
        let focus = own_focus(id.into(), window, cx).tab_stop(true);
        let is_focused = focus.is_focused(window) && window.last_input_was_keyboard();
        let ring = ring(&focus, 4., 0., window, cx);
        let (colours, says) = (cx.colours(), cx.t("chat.message.removePreviewsButton"));
        let remove = cx.listener(|_, event: &ClickEvent, _, cx| {
            cx.stop_propagation();
            let asks = !event.modifiers().shift;
            cx.emit(Pressed(Target::Do(Act::RemovePreviews { asks })));
        });
        let remove = div()
            .id(id)
            .named("remove-previews")
            .role(Role::Button)
            .aria_label(says.clone())
            .track_focus(&focus)
            .absolute()
            .top_0()
            .left_full()
            .ml(px(4.))
            .size(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .group("remove")
            .when(!is_focused, |it| it.opacity(0.))
            .group_hover("removable", |it| it.opacity(1.))
            .hover(|it| it.opacity(1.))
            .cursor_pointer()
            .tooltip(tip(says))
            .on_click(remove)
            .child(under_pointer())
            .child(
                icon(icon::XMARK)
                    .size(px(14.))
                    .text_color(colour(colours.fg_muted))
                    .group_hover("remove", |it| it.text_color(colour(colours.fg))),
            )
            .children(ring);
        let around = div().relative().group("removable").min_w_0();
        let around = around.when_some(widest, |it, widest| it.w_full().max_w(px(widest)));
        div()
            .w_full()
            .flex()
            .items_start()
            .child(around.child(under_pointer()).child(preview).child(remove))
    }
}

/// `body` in a card, with a bar at its left, and `thumbnail` in its corner.
pub(super) fn frame(
    bar: Option<Colour>,
    body: Div,
    thumbnail: Option<AnyView>,
    colours: &Colours,
) -> Div {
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
        .children(thumbnail.map(|it| {
            div().flex_none().self_stretch().max_h(px(80.)).flex().items_center().child(it)
        }))
}

/// There's no web view on this computer: what it would play opens in the browser.
struct NoPlayer;

impl Global for NoPlayer {}

/// A video there. It's a picture until Play's pressed: each player costs as much as a browser's page.
pub(super) struct YouTube {
    id: String,
    link: Arc<Link>,
    picture: Entity<PictureView>,
    player: Option<Entity<WebPlayer>>,
}

impl EventEmitter<Pressed> for YouTube {}

impl YouTube {
    fn play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if cx.has_global::<NoPlayer>() {
            return cx.emit(Pressed(Target::Link(self.link.clone())));
        }
        // No cookies, and what was pressed is what plays.
        let site = site();
        let address = format!("{site}/embed/{}?autoplay=1", self.id);
        let label = cx.t("media.youtube.video");
        let player = cx.new(|cx| WebPlayer::new(address, label, window, cx));
        cx.subscribe(&player, |this, _, told, cx| match told {
            Told::Link(address) => {
                let link = Link { address: address.clone(), title: None };
                cx.emit(Pressed(Target::Link(Arc::new(link))));
            }
            Told::Unavailable => {
                cx.set_global(NoPlayer);
                this.player = None;
                cx.emit(Pressed(Target::Link(this.link.clone())));
                cx.notify();
            }
            Told::Over => {
                this.player = None;
                cx.notify();
            }
        })
        .detach();
        window.focus(&player.focus_handle(cx), cx);
        self.player = Some(player);
        cx.notify();
    }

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
        let hint = if cx.has_global::<NoPlayer>() {
            cx.t("media.youtube.openOnYouTube")
        } else {
            cx.t("media.youtube.hint")
        };
        let address = div()
            .id("address")
            .truncate()
            .text_color(colour(colours.link))
            .hover(|it| it.underline())
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                cx.emit(Pressed(Target::Link(this.link.clone())));
            }))
            .child(text(link));
        let words = div()
            .min_w_0()
            .flex_1()
            .line_height(px(24.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(text(cx.t("media.youtube.video"))))
            .child(address)
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.8))
                    .text_color(colour(colours.fg_muted))
                    .child(text(hint)),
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

/// Where the players are. `compare/playing.mjs` has one of its own.
fn site() -> String {
    #[cfg(feature = "drive")]
    if let Ok(site) = std::env::var("PLAYERS") {
        return site;
    }
    "https://www.youtube-nocookie.com".into()
}

impl Render for YouTube {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let around = div().relative().w_full().max_w(px(500.)).aspect_ratio(16. / 9.);
        if let Some(player) = &self.player {
            return around.named("player").child(player.clone()).into_any_element();
        }
        let is_quiet = !cx.settings().privacy.youtube;
        let focus = own_focus("youtube".into(), window, cx).tab_stop(true);
        let is_link = cx.has_global::<NoPlayer>();
        let does = if is_link { "media.youtube.openOnYouTube" } else { "media.youtube.play" };
        let inside = if is_quiet {
            self.words(cx)
        } else {
            let mark = div().absolute().inset_0().flex().items_center().justify_center();
            let mark = mark.child(Self::mark(colours));
            div().size_full().relative().child(self.picture.clone()).child(mark).into_any_element()
        };
        let ring = ring(&focus, RADIUS_LG, 1., window, cx);
        around
            .id("youtube")
            .named("youtube")
            .role(if is_link { Role::Link } else { Role::Button })
            .aria_label(cx.t(does))
            .track_focus(&focus)
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.bg_subtle))
            .when(is_quiet, |it| it.border_1().border_color(colour(colours.border_dark)))
            .cursor_pointer()
            .tooltip(tip(cx.t(does)))
            .on_click(cx.listener(|this, _, window, cx| this.play(window, cx)))
            .child(under_pointer())
            .child(inside)
            .children(ring)
            .into_any_element()
    }
}
