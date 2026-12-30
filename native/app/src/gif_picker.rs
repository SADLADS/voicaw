//! Choosing a GIF (`GifPicker.jsx`), in the emoji picker: those that are liked just now, somebody's favourites, or what's searched
//! for. Klipy, whose they are, sees who looks at them: if Settings → Privacy says so, that's said before any are asked for.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, AvailableSpace, Bounds, ClickEvent, ContentMask, Context, Div, Entity,
    EventEmitter, FocusHandle, FontWeight, Pixels, Render, Role, SharedString, Stateful, Task,
    Window, canvas, div, point, prelude::*, px, size,
};
use voicaw_client::gifs::{Gif, Gifs, columns};

use crate::assets::icon;
use crate::button::{Button, Kind, own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{Picture, PictureView, Shape, Source, want};
use crate::scroll::{Bar, Place, Reach, around};
use crate::spaced::spaced;
use crate::ui::{colour, icon, text, tip, under_pointer};

/// Until somebody's stopped typing.
const SEARCHES_AFTER: Duration = Duration::from_millis(300);
/// Around them all, and between two.
const AROUND: f32 = 8.;
const BETWEEN: f32 = 6.;
/// More are asked for this long before the end.
const NEAR_END: f32 = 400.;
/// Drawn before they're seen: Tab goes to them.
const BESIDE: f32 = 150.;

pub struct Chosen(pub Gif);

struct Tile {
    picture: Entity<PictureView>,
    pick: FocusHandle,
    star: FocusHandle,
}

pub struct GifPicker {
    gifs: Gifs,
    /// What's searched for, or nothing.
    wanted: String,
    _typing: Option<Task<()>>,
    shows_favourites: bool,
    found: Vec<Gif>,
    next: Option<u32>,
    loading: Option<Task<()>>,
    trouble: Option<SharedString>,
    /// By their ids: those that are seen, and those near them.
    tiles: HashMap<String, Tile>,
    /// The one with the keyboard, once it was scrolled to.
    revealed: Option<String>,
    place: Place,
    has_started: bool,
}

impl EventEmitter<Chosen> for GifPicker {}

/// Where one is, from the top of them all.
struct Spot {
    index: usize,
    left: f32,
    top: f32,
    height: f32,
}

impl GifPicker {
    pub fn new(gifs: Gifs) -> Self {
        Self {
            gifs,
            wanted: String::new(),
            _typing: None,
            shows_favourites: false,
            found: Vec::new(),
            next: None,
            loading: None,
            trouble: None,
            tiles: HashMap::new(),
            revealed: None,
            place: Place::default(),
            has_started: false,
        }
    }

    fn may_show(&self, cx: &Context<Self>) -> bool {
        cx.settings().privacy.gifs || self.gifs.is_accepted()
    }

    fn is_favourites(&self) -> bool {
        self.shows_favourites && self.wanted.is_empty()
    }

    /// Once they may be shown.
    fn start(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.has_started, true) {
            return;
        }
        self.load(1, cx);
        let gifs = self.gifs.clone();
        cx.spawn(async move |this, cx| {
            // Those that were known stay if it fails.
            if gifs.ask_favourites().await.is_ok() {
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }

    /// What's typed changed.
    pub fn search(&mut self, words: &str, cx: &mut Context<Self>) {
        let words = words.trim().to_owned();
        if words.is_empty() {
            self._typing = None;
            return self.want(words, cx);
        }
        self._typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCHES_AFTER).await;
            let _ = this.update(cx, |this, cx| this.want(words, cx));
        }));
    }

    fn want(&mut self, words: String, cx: &mut Context<Self>) {
        if words == self.wanted {
            return;
        }
        self.wanted = words;
        self.to_top();
        if self.has_started {
            self.load(1, cx);
        }
        cx.notify();
    }

    fn to_top(&self) {
        self.place.set(Reach { at: px(0.), ..self.place.get() });
    }

    /// The first page is instead of all that's there.
    fn load(&mut self, page: u32, cx: &mut Context<Self>) {
        if page == 1 {
            self.found.clear();
        }
        (self.next, self.trouble) = (None, None);
        let (gifs, wanted) = (self.gifs.clone(), self.wanted.clone());
        // Another one instead of it ends it.
        self.loading = Some(cx.spawn(async move |this, cx| {
            let answer = gifs.page(&wanted, page).await;
            // Fails when it was closed.
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                match answer {
                    Ok(page) => {
                        for gif in page.gifs {
                            if this.found.iter().all(|one| one.id != gif.id) {
                                this.found.push(gif);
                            }
                        }
                        this.next = page.next;
                    }
                    Err(failure) => {
                        let instead = cx.t("media.gifs.loadFailed");
                        this.trouble = Some(failure.text(cx.language(), Some(&*instead)).into());
                    }
                }
                cx.notify();
            });
        }));
    }

    fn toggle(&self, gif: &Gif, cx: &mut Context<Self>) {
        let saved = self.gifs.toggle(gif);
        cx.notify();
        cx.spawn(async move |this, cx| {
            if saved.await.is_err() {
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
    }

    // ---- drawing

    /// What's said instead of any.
    fn nothing(&self, favourites: &[Gif], cx: &Context<Self>) -> Option<SharedString> {
        if self.is_favourites() {
            return favourites.is_empty().then(|| cx.t("media.gifs.noFavourites"));
        }
        if self.trouble.is_some() || self.loading.is_some() || !self.found.is_empty() {
            return self.trouble.clone();
        }
        Some(match &*self.wanted {
            "" => cx.t("media.gifs.none"),
            wanted => cx.t_with("media.gifs.noMatches", &[("query", &wanted)]),
        })
    }

    /// Under them all.
    fn end(&self, nothing: Option<SharedString>, cx: &mut Context<Self>) -> Div {
        let muted = colour(cx.colours().fg_muted);
        let says = |it: SharedString| div().p(px(24.)).text_center().child(text(it));
        let is_loading = !self.is_favourites() && self.loading.is_some();
        let warning = (!self.may_show(cx)).then(|| {
            let accept = cx.listener(|this, _: &ClickEvent, _, cx| {
                this.gifs.accept();
                cx.notify();
            });
            let label = cx.t("media.gifs.showAnyway");
            let button = Button::new("accept", label).kind(Kind::Secondary).called("accept");
            div()
                .px(px(16.))
                .py(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(16.))
                .text_center()
                .child(div().w_full().child(text(cx.t("media.gifs.privacyWarning"))))
                .child(button.on_press(accept))
        });
        let whose = div()
            .pt(px(10.))
            .pb(px(2.))
            .flex()
            .justify_center()
            .text_size(px(11.))
            .line_height(px(16.5))
            .child(spaced(cx.t("media.gifs.attribution"), px(0.44)));
        div()
            .w_full()
            .flex()
            .flex_col()
            .text_color(muted)
            .children(warning)
            .children(nothing.map(says))
            .children(is_loading.then(|| says(cx.t("media.gifs.loading"))))
            .child(whose)
    }

    fn lay_out(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let may_show = self.may_show(cx);
        let favourites = self.gifs.favourites();
        let nothing = if may_show { self.nothing(&favourites, cx) } else { None };
        let gifs = match () {
            () if nothing.is_some() || !may_show => Vec::new(),
            () if self.is_favourites() => favourites.clone(),
            () => self.found.clone(),
        };
        let across = f32::from(bounds.size.width) - 2. * AROUND;
        let columns = columns(&gifs);
        let width = (across - BETWEEN * (columns.len() - 1) as f32) / columns.len() as f32;
        let (mut spots, mut long) = (Vec::with_capacity(gifs.len()), 0f32);
        for (column, all) in columns.into_iter().enumerate() {
            let (left, mut top) = (AROUND + column as f32 * (width + BETWEEN), 0.);
            for index in all {
                let height = gifs[index].ratio() * width;
                long = long.max(top + height);
                spots.push(Spot { index, left, top: AROUND + top, height });
                top += height + BETWEEN;
            }
        }
        let mut end = self.end(nothing, cx).into_any_element();
        let room = size(AvailableSpace::Definite(px(across)), AvailableSpace::MinContent);
        let end_height = f32::from(end.layout_as_root(room, window, cx).height);

        let seen = f32::from(bounds.size.height);
        let whole = AROUND + long + end_height + AROUND;
        let mut at = f32::from(self.place.get().at);
        let has_keyboard =
            |tile: &Tile| tile.pick.is_focused(window) || tile.star.is_focused(window);
        let focused = self.tiles.iter().find(|(_, tile)| has_keyboard(tile));
        let focused = focused.map(|(id, _)| id.clone());
        if focused != self.revealed {
            self.revealed.clone_from(&focused);
            let spot = spots.iter().find(|spot| Some(&gifs[spot.index].id) == focused.as_ref());
            if let Some(spot) = spot.filter(|_| window.last_input_was_keyboard()) {
                at = at.max(spot.top + spot.height + BETWEEN - seen).min(spot.top - BETWEEN);
            }
        }
        self.place.set(Reach { at: px(at), furthest: px(whole - seen), seen: px(seen) });
        let at = f32::from(self.place.get().at);
        if let Some(next) = self.next
            && may_show
            && !self.is_favourites()
            && at + seen > whole - NEAR_END
        {
            self.load(next, cx);
        }

        spots.retain(|spot| {
            let is_near = spot.top + spot.height > at - BESIDE && spot.top < at + seen + BESIDE;
            is_near || Some(&gifs[spot.index].id) == focused.as_ref()
        });
        let near: Vec<_> = spots.iter().map(|spot| &gifs[spot.index].id).collect();
        self.tiles.retain(|id, _| near.contains(&id));
        let mut all = Vec::with_capacity(spots.len() + 1);
        for (n, spot) in spots.iter().enumerate() {
            let gif = &gifs[spot.index];
            let is_favourite = favourites.iter().any(|one| one.id == gif.id);
            let tile = self.tile(gif, is_favourite, n == 0, cx);
            all.push((tile, point(spot.left, spot.top - at), size(width, spot.height)));
        }
        all.push((end, point(AROUND, AROUND + long - at), size(across, end_height)));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let all = all.into_iter().map(|(mut one, place, room)| {
                let room = room.map(|side| AvailableSpace::Definite(px(side)));
                let place = bounds.origin + point(px(place.x), px(place.y));
                one.prepaint_as_root(place, room, window, cx);
                one
            });
            all.collect()
        })
    }

    /// `is_first`: of those drawn.
    fn tile(
        &mut self,
        gif: &Gif,
        is_favourite: bool,
        is_first: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tile = self.tiles.entry(gif.id.clone()).or_insert_with(|| {
            let source = Source::Gif(gif.preview.clone());
            if self.gifs.is_accepted() {
                want(&source, cx);
            }
            let size = gif.preview_width.zip(gif.preview_height);
            let picture =
                Picture { source, size, name: gif.title.clone().into(), is_spoiler: false };
            let picture = cx.new(|cx| PictureView::new(picture, Shape::Picked, cx));
            let focus = || cx.focus_handle().tab_stop(true);
            Tile { picture, pick: focus(), star: focus() }
        });
        let colours = cx.colours();
        let label = match &*gif.title {
            "" => cx.t("media.gifs.untitled"),
            title => title.to_owned().into(),
        };
        let group = SharedString::from(format!("gif {}", gif.id));
        let (picked, liked) = (gif.clone(), gif.clone());
        let pick = div()
            .id("pick")
            .role(Role::Button)
            .aria_label(label)
            .track_focus(&tile.pick)
            .size_full()
            .cursor_pointer()
            .when(!gif.title.is_empty(), |it| it.tooltip(tip(gif.title.clone())))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(Chosen(picked.clone()))))
            .child(tile.picture.clone())
            // A little brighter.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(6.))
                    .group_hover(group.clone(), |it| it.bg(gpui::white().opacity(0.07))),
            );
        let star = cx.t(match is_favourite {
            true => "media.gifs.removeFavourite",
            false => "media.gifs.addFavourite",
        });
        let shade = if is_favourite { colour(colours.action) } else { gpui::white() };
        let tile_star = tile.star.clone();
        let star = div()
            .id("star")
            .role(Role::Button)
            .aria_label(star)
            .aria_toggled(if is_favourite { gpui::Toggled::True } else { gpui::Toggled::False })
            .track_focus(&tile_star)
            .relative()
            .size(px(28.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(0.55))
            .cursor_pointer()
            .opacity(if is_favourite { 1. } else { 0. })
            .group_hover(group.clone(), |it| it.opacity(1.))
            .focus_visible(|it| it.opacity(1.))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.toggle(&liked, cx);
            }))
            .child(under_pointer())
            .child(icon(icon::STAR).size(px(13.)).text_color(shade));
        let star = star.when(is_first, |it| it.named("first-star"));
        let line = colour(colours.accent);
        let is_at = tile.pick.clone();
        div()
            .id(SharedString::from(gif.id.clone()))
            .group(group)
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(px(6.))
            .bg(colour(colours.bg_base))
            .child(pick)
            // Round it, on the inside.
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        if is_at.is_focused(window) && window.last_input_was_keyboard() {
                            let ring = gpui::quad(
                                bounds,
                                px(6.),
                                gpui::transparent_black(),
                                px(2.),
                                line,
                                Default::default(),
                            );
                            window.paint_quad(ring);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(div().absolute().top(px(4.)).right(px(4.)).child(star))
            .when(is_first, |it| it.named("first-gif"))
            .into_any_element()
    }

    fn views(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let count = self.gifs.favourites().len();
        let favourites = match count {
            0 => cx.t("media.gifs.favourites"),
            _ => cx.t_with("media.gifs.favouritesNumber", &[("number", &count)]),
        };
        let trending = cx.t("media.gifs.trending");
        let of = cx.t("media.gifs.tabs");
        let mut view = |label, name: &'static str, is_favourites: bool| {
            let is_chosen = self.shows_favourites == is_favourites;
            tab(name, label, is_chosen, true, window, cx)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.shows_favourites = is_favourites;
                    this.to_top();
                    cx.notify();
                }))
                .named(name)
        };
        let all = [view(trending, "trending", false), view(favourites, "favourites", true)];
        let row = div().id("views").role(Role::TabList).aria_label(of);
        div().child(row.flex().gap(px(4.)).pt(px(6.)).px(px(8.)).children(all))
    }
}

/// One of the emoji picker's, or a smaller one under what's searched for.
pub fn tab(
    id: &'static str,
    label: SharedString,
    is_chosen: bool,
    is_small: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let (front, lit) = (colour(colours.fg), colour(colours.bg_elevated_hover));
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    let (size, across, down) = if is_small { (13., 8., 3.) } else { (14., 10., 4.) };
    div()
        .id(id)
        .role(Role::Tab)
        .aria_selected(is_chosen)
        .track_focus(&focus)
        .relative()
        .px(px(across))
        .py(px(down))
        .rounded(px(4.))
        .text_size(px(size))
        .line_height(px(size * 1.5))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .map(|it| match is_chosen {
            true => it.bg(colour(colours.bg_base)).text_color(front),
            false => {
                it.text_color(colour(colours.fg_muted)).hover(|it| it.bg(lit).text_color(front))
            }
        })
        .child(text(label))
        .children(ring(&focus, 4., 0., window, cx))
}

impl Render for GifPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let may_show = self.may_show(cx);
        if may_show {
            self.start(cx);
        }
        let views = (may_show && self.wanted.is_empty()).then(|| self.views(window, cx));
        let this = cx.entity();
        let all = canvas(
            move |bounds, window, cx| this.update(cx, |this, cx| this.lay_out(bounds, window, cx)),
            |bounds, all, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for mut one in all {
                        one.paint(window, cx);
                    }
                });
            },
        );
        let scrolled = around("gifs", &self.place, Bar::Page, all, window, cx).size_full();
        let all = div().relative().flex_1().min_h_0().child(under_pointer()).child(scrolled);
        div().flex_1().min_h_0().flex().flex_col().children(views).child(all.named("gifs"))
    }
}
