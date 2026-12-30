//! What lies over a PDF's pages: selecting and copying their words, what's found of them, and links.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, Bounds, ClickEvent, ClipboardItem, Context, Corners, Hsla, MouseButton,
    MouseDownEvent, PathBuilder, Pixels, Point, Role, Task, Window, div, fill, prelude::*, px, rgb,
    rgba,
};
use voicaw_client::editor::words::word_at;
use voicaw_pdf::{Findable, Link, Place, Quad, Target};

use super::PdfPages;
use super::drawer::{Ask, Page};
use super::finding::Found;
use crate::named::Named;
use crate::ui::tip;

/// Of what's found, and the one it's at (PDF.js's `.highlight`).
const FOUND: u32 = 0xb400_aa40;
const CURRENT: u32 = 0x0064_0040;
const ROUND: Pixels = px(4.);
/// How far from the top the one it's at is.
const ABOVE: f64 = 50.;
/// While something's selected beyond an edge, it scrolls this often, by a part of how far beyond that is.
const SCROLLS: Duration = Duration::from_millis(16);
const PART: f32 = 0.2;

/// A place on a page.
type At = (usize, Place);

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Letter,
    Word,
    Line,
}

#[derive(Default)]
pub struct Selected {
    /// What was pressed first: the other end goes on from it.
    first: Range<At>,
    now: Range<At>,
    /// While the button's held.
    by: Option<Unit>,
    mouse: Point<Pixels>,
    scrolling: Option<Task<()>>,
}

impl Selected {
    pub fn is_selecting(&self) -> bool {
        self.by.is_some()
    }

    fn on(&self, page: usize) -> Option<Range<Place>> {
        let Range { start, end } = &self.now;
        if start == end || !(start.0..=end.0).contains(&page) {
            return None;
        }
        let from = if page == start.0 { start.1 } else { Place::default() };
        let to = if page == end.0 { end.1 } else { Place { line: usize::MAX, char: usize::MAX } };
        Some(from..to)
    }
}

impl PdfPages {
    /// What's there once a page near what's seen was read.
    fn page_read(&self, page: usize) -> Option<&Arc<Page>> {
        self.read.get(&page)?.as_ref()
    }

    pub(super) fn add_page(&mut self, page: usize, read: Option<Page>, cx: &mut Context<Self>) {
        let read = read.map(Arc::new);
        self.read.insert(page, read.clone());
        self.look_through(vec![(page, read)], cx);
        self.ask_next();
        cx.notify();
    }

    /// Those near what's seen, and the one that's needed next to find something.
    pub(super) fn ask_for(&mut self, near: Range<usize>) {
        for page in near.rev().filter(|page| !self.read.contains_key(page)) {
            if self.asked.insert(page) {
                self.drawer.ask(Ask::Page(page));
            }
        }
    }

    fn ask_next(&mut self) {
        if let Some(page) = self.finding.needs()
            && !self.read.contains_key(&page)
            && self.asked.insert(page)
        {
            self.drawer.ask(Ask::Page(page));
        }
    }

    // ------------------------------------------------------------ finding

    /// From the page it's on. Nothing's found any more without `text`.
    pub fn find(&mut self, text: &str, cx: &mut Context<Self>) {
        self.finding.start(text, self.drawer.sizes.len(), self.page());
        let read = self.read.iter().map(|(page, read)| (*page, read.clone())).collect();
        self.look_through(read, cx);
        self.ask_next();
        cx.notify();
    }

    pub fn find_next(&mut self, is_back: bool, cx: &mut Context<Self>) {
        let to = self.finding.step(is_back);
        self.show_found(to, cx);
        self.ask_next();
    }

    pub fn found(&self) -> Found {
        self.finding.found()
    }

    /// Not on the window's thread, as pages can be long.
    fn look_through(&self, pages: Vec<(usize, Option<Arc<Page>>)>, cx: &mut Context<Self>) {
        let Some((turn, wanted)) = self.finding.wanted() else { return };
        if pages.is_empty() {
            return;
        }
        let looking = cx.background_spawn(async move {
            let find = |page: Arc<Page>| Findable::new(&page.text).find(&wanted);
            let look = |(page, read): (usize, Option<_>)| (page, read.map_or_else(Vec::new, find));
            pages.into_iter().map(look).collect()
        });
        cx.spawn(async move |this, cx| {
            let found = looking.await;
            let _ = this.update(cx, |this, cx| {
                let to = this.finding.add(turn, found);
                this.show_found(to, cx);
                this.ask_next();
            });
        })
        .detach();
    }

    fn show_found(&mut self, to: Option<(usize, Range<Place>)>, cx: &mut Context<Self>) {
        cx.notify();
        let Some((page, place)) = to else { return };
        let quads = self.page_read(page).map(|read| read.text.quads(place)).unwrap_or_default();
        let (Some(first), Some(area)) = (quads.first(), self.layout.page(page)) else { return };
        let scale = f64::from(self.layout.scale);
        let (from, to) = ends(first);
        self.scrolled.1 =
            area.top as f64 + f64::from(from.1) * scale - ABOVE * f64::from(self.density);
        // Across only if it can't be seen.
        let (left, right) = (f64::from(from.0) * scale, f64::from(to.0) * scale);
        let (left, right) = (area.left as f64 + left, area.left as f64 + right);
        if left < self.scrolled.0 || right > self.scrolled.0 + self.seen.width as f64 {
            self.scrolled.0 = (left + right - self.seen.width as f64) / 2.;
        }
        self.stay_inside();
    }

    // ------------------------------------------------------------ selecting

    /// In points, on the page there or the one above it.
    fn point_at(&self, mouse: Point<Pixels>) -> Option<(usize, (f32, f32))> {
        let (x, y) = self.place(mouse);
        let spot = self.layout.spot(x, y)?;
        Some((spot.page, (spot.x as f32, spot.y as f32)))
    }

    pub(super) fn is_on_text(&self, mouse: Point<Pixels>) -> bool {
        self.point_at(mouse)
            .is_some_and(|(page, at)| self.page_read(page).is_some_and(|read| read.text.is_at(at)))
    }

    fn unit_at(&self, mouse: Point<Pixels>, by: Unit) -> Option<Range<At>> {
        let (page, at) = self.point_at(mouse)?;
        let text = &self.page_read(page)?.text;
        let place = if by == Unit::Letter { text.nearest(at) } else { text.letter(at) }?;
        let line = &text.lines[place.line];
        let range = match by {
            Unit::Letter => place.char..place.char,
            Unit::Word => {
                let byte = line.text.char_indices().nth(place.char).map_or(0, |(byte, _)| byte);
                let word = word_at(&line.text, byte);
                let chars = |to: usize| line.text[..to].chars().count();
                chars(word.start)..chars(word.end)
            }
            Unit::Line => 0..line.length(),
        };
        let place = |char| (page, Place { char, ..place });
        Some(place(range.start)..place(range.end))
    }

    pub(super) fn press(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        crate::selecting::let_go(cx);
        let by = match event.click_count {
            2 => Unit::Word,
            count if count > 2 => Unit::Line,
            _ => Unit::Letter,
        };
        self.selected.by = Some(by);
        if by == Unit::Letter && event.modifiers.shift && self.selected.now != Range::default() {
            self.select_to(event.position, cx);
        } else {
            self.selected.first = self.unit_at(event.position, by).unwrap_or_default();
            self.selected.now = self.selected.first.clone();
        }
        cx.notify();
    }

    pub(super) fn select_to(&mut self, mouse: Point<Pixels>, cx: &mut Context<Self>) {
        self.selected.mouse = mouse;
        let first = self.selected.first.clone();
        // Pressed where there are no words, or where they aren't known yet.
        let by = self.selected.by.unwrap_or(Unit::Letter);
        if let Some(unit) = self.unit_at(mouse, by) {
            if first == Range::default() {
                self.selected.first = unit.clone();
            }
            let first = &self.selected.first;
            self.selected.now = unit.start.min(first.start)..unit.end.max(first.end);
            cx.notify();
        }
        if self.beyond() != px(0.) && self.selected.scrolling.is_none() {
            self.selected.scrolling = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(SCROLLS).await;
                    if !this.update(cx, Self::scroll_on).unwrap_or(false) {
                        return;
                    }
                }
            }));
        }
    }

    /// How far above or under what's seen the pointer is.
    fn beyond(&self) -> Pixels {
        let (y, seen) = (self.selected.mouse.y, self.bounds);
        (y - seen.top()).min(px(0.)) + (y - seen.bottom()).max(px(0.))
    }

    /// False once that's over.
    fn scroll_on(&mut self, cx: &mut Context<Self>) -> bool {
        let by = self.beyond();
        if by == px(0.) || !self.selected.is_selecting() {
            self.selected.scrolling = None;
            return false;
        }
        self.scrolled.1 += f64::from(f32::from(by) * PART * self.density);
        self.stay_inside();
        self.select_to(self.selected.mouse, cx);
        cx.notify();
        true
    }

    pub(super) fn release(&mut self, cx: &mut Context<Self>) {
        self.selected.by = None;
        self.selected.scrolling = None;
        #[cfg(target_os = "linux")]
        if let Some(text) = self.selected_text() {
            cx.write_to_primary(ClipboardItem::new_string(text));
        }
        cx.notify();
    }

    /// Of the pages that are there, as in today's app.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        let near = self.near();
        let last = near.clone().rev().find_map(|page| {
            let text = &self.page_read(page)?.text;
            let line = text.lines.len().checked_sub(1)?;
            Some((page, Place { line, char: text.lines[line].length() }))
        });
        if let Some(last) = last {
            self.selected.first = (near.start, Place::default())..last;
            self.selected.now = self.selected.first.clone();
            cx.notify();
        }
    }

    fn selected_text(&self) -> Option<String> {
        let Range { start, end } = &self.selected.now;
        let on = |page| Some(self.page_read(page)?.text.copy(self.selected.on(page)?));
        let text: Vec<_> = (start.0..=end.0).filter_map(on).filter(|it| !it.is_empty()).collect();
        (!text.is_empty()).then(|| text.join("\n"))
    }

    /// Says whether anything was selected.
    pub fn copy(&self, cx: &mut Context<Self>) -> bool {
        let text = self.selected_text();
        let is_any = text.is_some();
        text.into_iter().for_each(|it| cx.write_to_clipboard(ClipboardItem::new_string(it)));
        is_any
    }

    // ------------------------------------------------------------ drawing

    /// Where something on a page is in the window.
    fn quad_in_window(&self, page: usize, quad: &Quad) -> Option<[Point<Pixels>; 4]> {
        let area = self.layout.page(page)?;
        let scale = f64::from(self.layout.scale);
        Some(quad.map(|(x, y)| {
            let (x, y) = (f64::from(x) * scale, f64::from(y) * scale);
            self.in_window(area.left as f64 + x, area.top as f64 + y, 0., 0.).origin
        }))
    }

    fn paint_quad(
        &self,
        page: usize,
        quad: &Quad,
        shade: Hsla,
        round: Pixels,
        window: &mut Window,
    ) {
        let Some(corners) = self.quad_in_window(page, quad) else { return };
        let area = Bounds::from_corners(
            corners.iter().copied().reduce(|a, b| a.min(&b)).unwrap_or_default(),
            corners.iter().copied().reduce(|a, b| a.max(&b)).unwrap_or_default(),
        );
        if !area.intersects(&self.bounds) {
            return;
        }
        // Level, or upright.
        if quad[0].1 == quad[1].1 || quad[0].0 == quad[1].0 {
            let mut box_ = fill(area, shade);
            box_.corner_radii = Corners::all(round);
            window.paint_quad(box_);
            return;
        }
        let mut path = PathBuilder::fill();
        path.add_polygon(&corners, true);
        if let Ok(path) = path.build() {
            window.paint_path(path, shade);
        }
    }

    pub(super) fn paint_over(&self, page: usize, selection: Hsla, window: &mut Window) {
        let Some(read) = self.page_read(page) else { return };
        for (place, is_current) in self.finding.on(page) {
            let shade = rgba(if is_current { CURRENT } else { FOUND }).into();
            for quad in read.text.quads(place) {
                self.paint_quad(page, &quad, shade, ROUND, window);
            }
        }
        for quad in self.selected.on(page).map(|on| read.text.quads(on)).unwrap_or_default() {
            self.paint_quad(page, &quad, selection, px(0.), window);
        }
    }

    pub(super) fn links(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let pages = self.layout.pages_in(self.seen.top..self.seen.bottom());
        let all = pages.filter_map(|page| Some((page, self.page_read(page)?)));
        all.flat_map(|(page, read)| read.links.iter().enumerate().map(move |link| (page, link)))
            .filter_map(|(page, (at, link))| self.link(page, at, link, cx))
            .collect()
    }

    fn link(&self, page: usize, at: usize, link: &Link, cx: &Context<Self>) -> Option<AnyElement> {
        let corners = self.quad_in_window(page, &link.place)?;
        let from = corners.iter().copied().reduce(|a, b| a.min(&b))?;
        let to = corners.iter().copied().reduce(|a, b| a.max(&b))?;
        let place = Bounds::from_corners(from, to);
        if !place.intersects(&self.bounds) {
            return None;
        }
        let (from, target) = (from - self.bounds.origin, link.target.clone());
        let address = match &target {
            Target::Web(address) => Some(address.clone()),
            Target::Page { .. } => None,
        };
        let link = div()
            .id(("pdf-link", page * 100_000 + at))
            .named_as(|| format!("link {} on {}", at + 1, page + 1))
            .role(Role::Link)
            .absolute()
            .left(from.x)
            .top(from.y)
            .w(place.size.width)
            .h(place.size.height)
            .block_mouse_except_scroll()
            .cursor_pointer()
            .hover(|it| it.bg(Hsla::from(rgb(0xff_ff00)).opacity(0.2)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.follow_to(&target, cx)));
        Some(
            match address {
                Some(address) => link.aria_label(address.clone()).tooltip(tip(address)),
                None => link,
            }
            .into_any_element(),
        )
    }

    /// Where a link or a line of the contents leads.
    pub fn follow_to(&mut self, target: &Target, cx: &mut Context<Self>) {
        match target {
            // Never anything but `http:`, `https:` or `mailto:`.
            Target::Web(address) => cx.open_url(address),
            Target::Page { page, top } => {
                let down = top.map_or(0., |top| f64::from(top * self.layout.scale));
                self.go_down(*page, down, cx);
            }
        }
    }
}

/// The upper left and the lower right of what it covers.
fn ends(quad: &Quad) -> ((f32, f32), (f32, f32)) {
    quad.iter().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(from, to), at| {
        ((from.0.min(at.0), from.1.min(at.1)), (to.0.max(at.0), to.1.max(at.1)))
    })
}
