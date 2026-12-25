//! A PDF's pages, one under another, as in today's reader (`client/src/components/PdfReader.jsx`). Only
//! what's on or near the screen is drawn and kept.

mod drawer;
mod layout;

use std::mem;
use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    Bounds, Context, Corners, PinchEvent, Pixels, Point, Render, RenderImage, ScrollEvent, Window,
    canvas, div, fill, point, prelude::*, px, size, white,
};
use voicaw_pdf::Part;

use crate::scroll::{self, Bar, Place, Reach, around};
use crate::{bench, ui};
pub use drawer::Drawer;
use drawer::{Drawn, PATIENCE};
use layout::{Area, Layout, Spot};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Zoom {
    /// As wide as fits, but no bigger than is good to read; a wide page all of it.
    #[default]
    Auto,
    Width,
    Page,
    /// 1 is a page's real size.
    Scale(f32),
}

const SMALLEST: f32 = 0.25;
const BIGGEST: f32 = 5.;
/// PDF.js's, so a PDF looks as big as in today's app.
const BIGGEST_AUTO: f32 = 1.25;
const BESIDE: f32 = 40.;
const ABOVE: f32 = 5.;
/// The window's pixels for a point.
const REAL_SIZE: f32 = 96. / 72.;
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
    /// The second of them, for the wheel and the bar.
    place: Place,
    /// Where that was the last time.
    placed: Pixels,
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
}

impl PdfPages {
    pub fn new(
        drawer: Drawer,
        mut drawn: futures::channel::mpsc::UnboundedReceiver<Drawn>,
        zoom: Zoom,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            while let Some(drawn) = drawn.next().await {
                if this.update(cx, |this, cx| this.add(drawn, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        Self {
            drawer,
            zoom,
            layout: Layout::default(),
            density: 1.,
            seen: Area { left: 0, top: 0, width: 0, height: 0 },
            scrolled: (0., 0.),
            place: Place::default(),
            placed: px(0.),
            bounds: Bounds::default(),
            pictures: Vec::new(),
            old: Vec::new(),
            broken: Vec::new(),
            sharp: false,
        }
    }

    /// The page at the middle of what's seen, from 0.
    pub fn page(&self) -> usize {
        self.layout.page_at(self.seen.top + self.seen.height / 2)
    }

    pub fn scale(&self) -> f32 {
        self.layout.scale / self.density / REAL_SIZE
    }

    pub fn go_to(&mut self, page: usize, cx: &mut Context<Self>) {
        let page = page.min(self.drawer.sizes.len().saturating_sub(1));
        if let Some(page) = self.layout.page(page) {
            self.scrolled.1 = page.top as f64;
            self.stay_inside();
            cx.notify();
        }
    }

    /// The middle of what's seen stays there.
    pub fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        self.zoom_around(zoom, self.bounds.center(), cx);
    }

    fn zoom_around(&mut self, zoom: Zoom, middle: Point<Pixels>, cx: &mut Context<Self>) {
        self.zoom = match zoom {
            Zoom::Scale(scale) => Zoom::Scale(scale.clamp(SMALLEST, BIGGEST)),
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
        self.place.set(Reach {
            at: pixels(self.scrolled.1),
            furthest: pixels((self.layout.height - height).max(0) as f64),
            seen: pixels(height as f64),
        });
        self.placed = self.place.get().at;
        let (left, top) = (self.scrolled.0.round() as i64, self.scrolled.1.round() as i64);
        self.seen = Area { left, top, width, height };
    }

    /// The wheel or the bar moved it.
    fn follow(&mut self) {
        let by = self.place.get().at - self.placed;
        if by != px(0.) {
            self.scrolled.1 += f64::from(f32::from(by) * self.density);
            self.stay_inside();
        }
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
            self.stay_inside();
        }

        // Half a screen above and below as well, so it's there before it's scrolled to.
        let seen = self.seen;
        let near = Area { top: seen.top - seen.height / 2, height: 2 * seen.height, ..seen };
        let pages = self.layout.pages_in(near.top..near.bottom());
        let mut parts: Vec<(Part, i64)> = pages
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

    fn paint(&self, window: &mut Window) {
        for page in self.layout.pages_in(self.seen.top..self.seen.bottom()) {
            let Some(at) = self.layout.page(page) else { continue };
            let (left, top) = (at.left as f64, at.top as f64);
            let paper = self.in_window(left, top, at.width as f64, at.height as f64);
            // Only what's seen of it: it can be far bigger than anything that can be drawn.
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
        let pages = div()
            .h_full()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let density = window.scale_factor();
                        this.update(cx, |this, cx| {
                            this.follow();
                            this.arrange(bounds, density, cx);
                        });
                    },
                    move |_, (), window, cx| painted.read(cx).paint(window),
                )
                .size_full(),
            );
        around("pages", &self.place, Bar::Page, pages, window, cx).size_full()
    }
}
