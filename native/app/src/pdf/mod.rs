//! A PDF's pages, one under another, as in today's reader (`client/src/components/PdfReader.jsx`), and that reader
//! round them. Only what's on or near the screen is drawn and kept.

mod bars;
mod drawer;
mod finding;
mod layout;
mod over;
pub mod reader;

use std::collections::{HashMap, HashSet};
use std::mem;
use std::ops::Range;
use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    App, Bounds, Context, Corners, CursorStyle, DispatchPhase, Entity, FocusHandle, HitboxBehavior,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels,
    Point, Render, RenderImage, ScrollEvent, Window, canvas, div, fill, point, prelude::*, px,
    size, white,
};
pub use voicaw_client::settings::PdfZoom as Zoom;
use voicaw_pdf::{Heading, Part};

use crate::assets::icon;
use crate::look::Looks;
use crate::scroll::{self, Bar, Place, Reach, across, around};
use crate::ui::{colour, falls};
use crate::{bench, ui};
pub use drawer::Drawer;
use drawer::{Ask, Drawn, PATIENCE, Page, Told};
use finding::Finding;
pub use finding::Found;
use layout::{Area, Layout, Spot};
use over::Selected;

/// PDF.js's, so a PDF looks as big as in today's app.
const BIGGEST_AUTO: f32 = 1.25;
const BESIDE: f32 = 40.;
const ABOVE: f32 = 5.;
/// The window's pixels for a point.
const REAL_SIZE: f32 = 96. / 72.;
/// What's selected.
const SELECTED: gpui::Rgba = gpui::Rgba { r: 0., g: 0., b: 1., a: 0.25 };
/// How far an arrow key goes.
const STEP: f32 = 40.;
/// How much a line of a wheel's notch makes it bigger.
const BIGGER: f32 = 1. / 6.;

/// What a page (or a part of it) looks like.
struct Picture {
    part: Part,
    image: Arc<RenderImage>,
}

pub struct PdfPages {
    drawer: Drawer,
    zoom: Zoom,
    layout: Layout,
    density: f32,
    /// What's seen of the layout, in its pixels: the middle of the pages is 0 across.
    seen: Area,
    /// More exact than `seen`, for slow scrolling.
    scrolled: (f64, f64),
    /// Of each of them, for the wheel and the bars.
    places: [Place; 2],
    /// Where those were the last time.
    placed: [Pixels; 2],
    /// Where this is in the window.
    bounds: Bounds<Pixels>,
    /// At the size they're now.
    pictures: Vec<Picture>,
    /// At the size before, stretched until all that's seen has been drawn again.
    old: Vec<Picture>,
    /// Takes too long to draw, or too much memory: they stay white.
    broken: Vec<usize>,
    /// All that's seen is drawn, as sharp as it gets.
    sharp: bool,
    /// Where to go once it's known how large the pages are: how far down a page, from 0 to 1.
    first: Option<(usize, f64)>,
    /// Those that were read. None: it can't be.
    read: HashMap<usize, Option<Arc<Page>>>,
    asked: HashSet<usize>,
    is_over_text: bool,
    focus: FocusHandle,
    selected: Selected,
    finding: Finding,
    contents: Arc<Vec<Heading>>,
}

impl PdfPages {
    pub fn new(
        drawer: Drawer,
        mut told: UnboundedReceiver<Told>,
        zoom: Zoom,
        first: Option<(usize, f64)>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            while let Some(told) = told.next().await {
                let hear = |this: &mut Self, cx: &mut Context<Self>| match told {
                    Told::Drawn(drawn) => this.add(drawn, cx),
                    Told::Contents(contents) => {
                        this.contents = Arc::new(contents);
                        cx.notify();
                    }
                    Told::Page(page, read) => this.add_page(page, read, cx),
                };
                if this.update(cx, hear).is_err() {
                    return;
                }
            }
        })
        .detach();
        drawer.ask(Ask::Contents);
        Self {
            drawer,
            zoom,
            layout: Layout::default(),
            density: 1.,
            seen: Area { left: 0, top: 0, width: 0, height: 0 },
            scrolled: (0., 0.),
            places: Default::default(),
            placed: Default::default(),
            bounds: Bounds::default(),
            pictures: Vec::new(),
            old: Vec::new(),
            broken: Vec::new(),
            sharp: false,
            first,
            read: HashMap::new(),
            asked: HashSet::new(),
            is_over_text: false,
            focus: cx.focus_handle(),
            selected: Selected::default(),
            finding: Finding::default(),
            contents: Arc::default(),
        }
    }

    /// The page at the middle of what's seen, from 0.
    pub fn page(&self) -> usize {
        self.layout.page_at(self.seen.top + self.seen.height / 2)
    }

    pub fn scale(&self) -> f32 {
        self.layout.scale / self.density / REAL_SIZE
    }

    pub fn count(&self) -> usize {
        self.drawer.sizes.len()
    }

    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Its own list of what's in it. Empty if there's none, or it isn't known yet.
    pub fn contents(&self) -> &Arc<Vec<Heading>> {
        &self.contents
    }

    pub fn go_to(&mut self, page: usize, cx: &mut Context<Self>) {
        self.go_down(page, 0., cx);
    }

    /// `down`: how much of the page is above what's seen.
    fn go_down(&mut self, page: usize, down: f64, cx: &mut Context<Self>) {
        if let Some(page) = self.layout.page(page.min(self.count().saturating_sub(1))) {
            self.scrolled.1 = page.top as f64 + down;
            self.stay_inside();
            cx.notify();
        }
    }

    /// The page at the top, and how much of it is above that, from 0 to 1. None until it's drawn.
    pub fn at(&self) -> Option<(usize, f64)> {
        let page = self.layout.page_at(self.seen.top);
        let area = self.layout.page(page)?;
        let down = (self.seen.top - area.top) as f64 / area.height as f64;
        Some((page, down.clamp(0., 1.)))
    }

    pub fn is_smallest(&self) -> bool {
        self.scale() <= Zoom::SMALLEST
    }

    pub fn is_biggest(&self) -> bool {
        self.scale() >= Zoom::BIGGEST
    }

    /// The middle of what's seen stays there.
    pub fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        self.zoom_around(zoom, self.bounds.center(), cx);
    }

    fn zoom_around(&mut self, zoom: Zoom, middle: Point<Pixels>, cx: &mut Context<Self>) {
        self.zoom = match zoom {
            Zoom::Scale(scale) => Zoom::Scale(scale.clamp(Zoom::SMALLEST, Zoom::BIGGEST)),
            zoom => zoom,
        };
        self.lay_out(middle);
        cx.notify();
    }

    fn add(&mut self, drawn: Drawn, cx: &mut Context<Self>) {
        let Drawn { part, pixels } = drawn;
        // Drawn by us, so always as big as it says.
        let image =
            pixels.and_then(|pixels| ui::image(pixels, part.width.into(), part.height.into()));
        match image {
            // Zoomed since: no use any more.
            Some(_) if part.scale != self.layout.scale => {}
            Some(image) => {
                self.pictures.push(Picture { part, image });
            }
            None => self.broken.push(part.page),
        }
        cx.notify();
    }

    /// In the screen's pixels for a point.
    fn wanted_scale(&self) -> f32 {
        let Some(page) = self.drawer.sizes.get(self.page()) else { return 1. };
        let fits = |length: Pixels, around: f32, points: f32| {
            ((f32::from(length) - around) / (points * REAL_SIZE)).max(0.05)
        };
        let width = fits(self.bounds.size.width, BESIDE, page.width);
        let height = fits(self.bounds.size.height, ABOVE, page.height);
        let scale = match self.zoom {
            Zoom::Auto if page.width > page.height => width.min(height).min(BIGGEST_AUTO),
            Zoom::Auto => width.min(BIGGEST_AUTO),
            Zoom::Width => width,
            Zoom::Page => width.min(height),
            Zoom::Scale(scale) => scale,
        };
        scale * REAL_SIZE * self.density
    }

    /// Where a place in the window is among the pages.
    fn place(&self, at: Point<Pixels>) -> (f64, f64) {
        let from = at - self.bounds.origin;
        let across = |at: Pixels| f64::from(f32::from(at) * self.density);
        (self.scrolled.0 + across(from.x), self.scrolled.1 + across(from.y))
    }

    /// Lays the pages out again if they're to be another size, and what's at `middle` stays there.
    fn lay_out(&mut self, middle: Point<Pixels>) {
        let scale = self.wanted_scale();
        if scale != self.layout.scale {
            let (x, y) = self.place(middle);
            let spot: Option<Spot> = self.layout.spot(x, y);
            self.layout = Layout::new(&self.drawer.sizes, scale, self.density);
            match spot.and_then(|spot| self.layout.find(spot)) {
                Some(now) => {
                    self.scrolled.0 += now.0 - x;
                    self.scrolled.1 += now.1 - y;
                }
                None => self.scrolled = (0., 0.),
            }
            // What was all there is worth stretching; what was only half drawn isn't.
            if self.sharp {
                self.old = mem::take(&mut self.pictures);
            } else {
                self.pictures.clear();
            }
        }
        self.stay_inside();
    }

    fn stay_inside(&mut self) {
        let length = |pixels: Pixels| (f32::from(pixels) * self.density).round() as i64;
        let (width, height) = (length(self.bounds.size.width), length(self.bounds.size.height));
        // Pages narrower than the window are in its middle, and don't move across.
        let most = ((self.layout.width - width) as f64 / 2.).max(0.);
        let half = width as f64 / 2.;
        self.scrolled.0 = (self.scrolled.0 + half).clamp(-most, most) - half;
        self.scrolled.1 = self.scrolled.1.clamp(0., (self.layout.height - height).max(0) as f64);
        let pixels = |length: f64| px((length / f64::from(self.density)) as f32);
        for (place, (at, furthest, seen)) in self.places.iter().zip([
            (self.scrolled.0 + half + most, 2. * most, width),
            (self.scrolled.1, (self.layout.height - height).max(0) as f64, height),
        ]) {
            place.set(Reach {
                at: pixels(at),
                furthest: pixels(furthest),
                seen: pixels(seen as f64),
            });
        }
        self.placed = self.places.each_ref().map(|place| place.get().at);
        let (left, top) = (self.scrolled.0.round() as i64, self.scrolled.1.round() as i64);
        self.seen = Area { left, top, width, height };
    }

    /// The wheel or a bar moved it.
    fn follow(&mut self) {
        let [x, y] = [0, 1].map(|n| {
            let by = self.places[n].get().at - self.placed[n];
            f64::from(f32::from(by) * self.density)
        });
        if (x, y) != (0., 0.) {
            self.scrolled.0 += x;
            self.scrolled.1 += y;
            self.stay_inside();
        }
    }

    /// Half a screen above and below as well, so it's there before it's scrolled to.
    fn near_area(&self) -> Area {
        let seen = self.seen;
        Area { top: seen.top - seen.height / 2, height: 2 * seen.height, ..seen }
    }

    fn near(&self) -> Range<usize> {
        let near = self.near_area();
        self.layout.pages_in(near.top..near.bottom())
    }

    /// Asks for what's to be drawn, and forgets what's far away.
    fn arrange(&mut self, bounds: Bounds<Pixels>, density: f32, cx: &mut Context<Self>) {
        let first = self.layout.scale == 0.;
        // Not for every frame: pages can be of different sizes, and scrolling mustn't zoom.
        if first || bounds != self.bounds || density != self.density {
            self.bounds = bounds;
            self.density = density;
            self.lay_out(bounds.center());
        }
        if first {
            // The pages' middle in the window's.
            self.scrolled.0 = -(self.seen.width as f64) / 2.;
            if let Some((page, down)) = self.first.take()
                && let Some(area) = self.layout.page(page)
            {
                self.scrolled.1 = area.top as f64 + down * area.height as f64;
            }
            self.stay_inside();
            // What's round it says which page this is, and how large.
            cx.notify();
        }

        let (seen, near) = (self.seen, self.near_area());
        self.ask_for(self.near());
        let mut parts: Vec<(Part, i64)> = self
            .near()
            .filter(|page| !self.broken.contains(page))
            .flat_map(|page| self.layout.parts(page, &near))
            .map(|(part, at)| (part, (at.top - seen.bottom()).max(seen.top - at.bottom()).max(-1)))
            .collect();
        parts.sort_by_key(|(_, away)| *away);

        self.pictures.retain(|picture| parts.iter().any(|(part, _)| *part == picture.part));
        parts.retain(|(part, _)| !self.pictures.iter().any(|picture| picture.part == *part));
        let sharp = parts.first().is_none_or(|(_, away)| *away >= 0);
        if sharp {
            self.old.clear();
            if !self.sharp {
                bench::mark("pdf-sharp");
            }
        }
        self.sharp = sharp;
        if self.drawer.want(parts.into_iter().map(|(part, _)| part).collect()) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PATIENCE).await;
                this.update(cx, |_, cx| cx.notify())
            })
            .detach();
        }
    }

    /// In the window, on whole pixels of the screen.
    fn in_window(&self, left: f64, top: f64, width: f64, height: f64) -> Bounds<Pixels> {
        let pixels = |length: f64| px((length / f64::from(self.density)) as f32);
        let from = point(pixels(left - self.seen.left as f64), pixels(top - self.seen.top as f64));
        Bounds::new(self.bounds.origin + from, size(pixels(width), pixels(height)))
    }

    fn paint(&self, window: &mut Window, cx: &App) {
        let shadow = cx.colours().shadow;
        let shadows = [falls(shadow, 1., 2.), falls(shadow, 2., 8.)];
        // Further than any of them reaches.
        let around = self.bounds.dilate(px(20.));
        for page in self.layout.pages_in(self.seen.top..self.seen.bottom()) {
            let Some(at) = self.layout.page(page) else { continue };
            let (left, top) = (at.left as f64, at.top as f64);
            let paper = self.in_window(left, top, at.width as f64, at.height as f64);
            // Only what's seen of it: it can be far bigger than anything that can be drawn.
            window.paint_drop_shadows(paper.intersect(&around), Corners::default(), &shadows);
            window.paint_quad(fill(paper.intersect(&self.bounds), white()));
            for Picture { part, image } in self.old.iter().chain(&self.pictures) {
                if part.page != page {
                    continue;
                }
                let bigger = f64::from(self.layout.scale) / f64::from(part.scale);
                let place = self.in_window(
                    left + f64::from(part.left) * bigger,
                    top + f64::from(part.top) * bigger,
                    f64::from(part.width) * bigger,
                    f64::from(part.height) * bigger,
                );
                // Fails only when the graphics card has no room, and then the page stays white.
                let _ =
                    window.paint_image(place, place, Corners::default(), image.clone(), 0, false);
            }
            if self.broken.contains(&page) {
                self.paint_broken(paper, window, cx);
            }
            self.paint_over(page, SELECTED.into(), window);
        }
    }

    /// In the middle of a page that can't be drawn.
    fn paint_broken(&self, paper: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let side = px(32.);
        let at = paper.center() - point(side / 2., side / 2.);
        let shade = colour(voicaw_client::theme::Theme::Light.colours().danger);
        let _ = window.paint_svg(
            Bounds::new(at, size(side, side)),
            icon::TRIANGLE_EXCLAMATION.into(),
            None,
            Default::default(),
            shade,
            cx,
        );
    }

    /// Selecting with the mouse, wherever it goes meanwhile.
    fn listen(
        this: &Entity<Self>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) -> impl Fn(&mut Window, &mut App) + use<> {
        let area = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let this = this.clone();
        move |window, cx| {
            let is_text = this.read(cx).is_on_text(window.mouse_position());
            if is_text || this.read(cx).selected.is_selecting() {
                window.set_cursor_style(CursorStyle::IBeam, &area);
            }
            let (pressed, area) = (this.clone(), area.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let is_here = phase == DispatchPhase::Bubble && area.is_hovered(window);
                if is_here && event.button == MouseButton::Left {
                    pressed.update(cx, |this, cx| this.press(event, cx));
                }
            });
            let moved = this.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    moved.update(cx, |this, cx| {
                        if this.selected.is_selecting() {
                            this.select_to(event.position, cx);
                        } else if this.follows_pointer(event.position) {
                            cx.notify();
                        }
                    });
                }
            });
            let released = this.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    released.update(cx, |this, cx| {
                        if this.selected.is_selecting() {
                            this.release(cx);
                        }
                    });
                }
            });
        }
    }

    /// Says whether it's over words now and wasn't, or the other way round.
    fn follows_pointer(&mut self, mouse: Point<Pixels>) -> bool {
        let is_over = self.bounds.contains(&mouse) && self.is_on_text(mouse);
        mem::replace(&mut self.is_over_text, is_over) != is_over
    }

    /// Those that go from page to page. Says whether this was one.
    pub fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let held = event.keystroke.modifiers;
        if held.control || held.alt || held.platform {
            return false;
        }
        let page = self.page();
        match event.keystroke.key.as_str() {
            "left" | "pageup" => self.go_to(page.saturating_sub(1), cx),
            "right" | "pagedown" => self.go_to(page + 1, cx),
            "home" => self.go_to(0, cx),
            "end" => self.go_to(usize::MAX, cx),
            _ => return false,
        }
        true
    }

    /// While the pages themselves have the keyboard.
    fn own_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        let (step, most) = (f64::from(STEP * self.density), self.seen.height as f64 * 0.875);
        let by = match event.keystroke.key.as_str() {
            "up" => -step,
            "down" => step,
            "space" if held.shift => -most,
            "space" => most,
            _ => {
                if self.key(event, cx) {
                    cx.stop_propagation();
                }
                return;
            }
        };
        if !held.control && !held.alt {
            self.scrolled.1 += by;
            self.stay_inside();
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let by = event.delta.pixel_delta(scroll::LINE);
        if event.modifiers.secondary(cx) {
            let bigger = (by.y / scroll::LINE * BIGGER).exp();
            self.zoom_around(Zoom::Scale(self.scale() * bigger), event.position, cx);
        } else {
            self.scrolled.0 -= f64::from(f32::from(by.x) * self.density);
            self.stay_inside();
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_around(Zoom::Scale(self.scale() * (1. + event.delta)), event.position, cx);
    }
}

impl Render for PdfPages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (this, painted) = (cx.entity(), cx.entity());
        // The links lie where it's scrolled to by now.
        self.follow();
        let links = self.links(cx);
        let pages = div()
            .relative()
            .h_full()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::own_key))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let density = window.scale_factor();
                        this.update(cx, |this, cx| {
                            this.follow();
                            this.arrange(bounds, density, cx);
                        });
                        Self::listen(&this, bounds, window)
                    },
                    move |_, listen, window, cx| {
                        painted.read(cx).paint(window, cx);
                        listen(window, cx);
                    },
                )
                .size_full(),
            )
            .children(links);
        let [x, y] = self.places.clone();
        let pages = across("pages-across", &x, Bar::Page, pages, window, cx).size_full();
        around("pages", &y, Bar::Page, pages, window, cx).size_full()
    }
}
