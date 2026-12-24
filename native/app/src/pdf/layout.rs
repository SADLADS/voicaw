//! Where a PDF's pages are, in the screen's own pixels: whole ones, so pages are sharp and never a pixel
//! apart, and as `i64`, as GPUI's `Pixels` can't tell neighbours apart far down a long PDF.

use std::ops::Range;

use voicaw_pdf::{Part, Size};

/// Around and between pages (today's: PDF.js's `--page-margin` and `--page-border`).
const EDGE: f64 = 10.;
const BETWEEN: f64 = 11.;
/// Pages are drawn in parts this big. Each needs the whole page read again, so not too small; and each
/// goes to the graphics card at once, so not too big.
const PART_WIDTH: i64 = 2048;
const PART_HEIGHT: i64 = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

impl Area {
    pub fn right(&self) -> i64 {
        self.left + self.width
    }

    pub fn bottom(&self) -> i64 {
        self.top + self.height
    }

    pub fn meets(&self, other: &Self) -> bool {
        self.left < other.right()
            && other.left < self.right()
            && self.top < other.bottom()
            && other.top < self.bottom()
    }
}

/// A place on a page, in points from its top left corner. Outside it too, beside a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub page: usize,
    pub x: f64,
    pub y: f64,
}

#[derive(Default)]
pub struct Layout {
    /// In the screen's pixels for each point.
    pub scale: f32,
    /// `left` from the middle, as pages are centred.
    pages: Vec<Area>,
    pub width: i64,
    pub height: i64,
}

impl Layout {
    /// `density`: the screen's pixels for each of the window's.
    pub fn new(sizes: &[Size], scale: f32, density: f32) -> Self {
        let gap = |size: f64| (size * f64::from(density)).round() as i64;
        let length = |points: f32| (f64::from(points) * f64::from(scale)).round().max(1.) as i64;
        let mut top = gap(EDGE);
        let mut widest = 0;
        let pages: Vec<_> = sizes
            .iter()
            .map(|size| {
                let (width, height) = (length(size.width), length(size.height));
                let page = Area { left: -width / 2, top, width, height };
                top = page.bottom() + gap(BETWEEN);
                widest = widest.max(width);
                page
            })
            .collect();
        let height = pages.last().map_or(0, Area::bottom) + gap(EDGE);
        Self { scale, pages, width: widest + 2 * gap(EDGE), height }
    }

    pub fn page(&self, page: usize) -> Option<Area> {
        self.pages.get(page).copied()
    }

    /// The page here, or the nearest above it.
    pub fn page_at(&self, y: i64) -> usize {
        self.pages.partition_point(|page| page.top <= y).saturating_sub(1)
    }

    /// The pages any part of which is between these.
    pub fn pages_in(&self, rows: Range<i64>) -> Range<usize> {
        let first = self.pages.partition_point(|page| page.bottom() <= rows.start);
        let end = self.pages.partition_point(|page| page.top < rows.end);
        first..end.max(first)
    }

    pub fn spot(&self, x: f64, y: f64) -> Option<Spot> {
        let page = self.page_at(y as i64);
        let area = self.page(page)?;
        let scale = f64::from(self.scale);
        Some(Spot { page, x: (x - area.left as f64) / scale, y: (y - area.top as f64) / scale })
    }

    pub fn find(&self, spot: Spot) -> Option<(f64, f64)> {
        let area = self.page(spot.page)?;
        let scale = f64::from(self.scale);
        Some((area.left as f64 + spot.x * scale, area.top as f64 + spot.y * scale))
    }

    /// The parts of a page that meet `seen`, from the top, and where they are.
    pub fn parts(&self, page: usize, seen: &Area) -> impl Iterator<Item = (Part, Area)> + use<> {
        let area = self.page(page).filter(|area| area.meets(seen));
        let (scale, seen) = (self.scale, *seen);
        area.into_iter().flat_map(move |area| {
            let within = |from: i64, to: i64, start: i64, length: i64, step: i64| {
                (from - start).max(0) / step..((to - start).min(length) + step - 1) / step
            };
            let rows = within(seen.top, seen.bottom(), area.top, area.height, PART_HEIGHT);
            let columns = within(seen.left, seen.right(), area.left, area.width, PART_WIDTH);
            rows.flat_map(move |row| columns.clone().map(move |column| (row, column))).filter_map(
                move |(row, column)| {
                    let (left, top) = (column * PART_WIDTH, row * PART_HEIGHT);
                    let width = (area.width - left).min(PART_WIDTH);
                    let height = (area.height - top).min(PART_HEIGHT);
                    let part = Part {
                        page,
                        scale,
                        left: left.try_into().ok()?,
                        top: top.try_into().ok()?,
                        width: width.try_into().ok()?,
                        height: height.try_into().ok()?,
                    };
                    let place = Area { left: area.left + left, top: area.top + top, width, height };
                    Some((part, place))
                },
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(pages: usize, scale: f32) -> Layout {
        Layout::new(&vec![Size { width: 600., height: 800. }; pages], scale, 1.)
    }

    #[test]
    fn pages_are_one_under_another() {
        let layout = Layout::new(
            &[Size { width: 600., height: 800. }, Size { width: 300., height: 100.4 }],
            1.5,
            2.,
        );
        assert_eq!(layout.page(0), Some(Area { left: -450, top: 20, width: 900, height: 1200 }));
        assert_eq!(layout.page(1), Some(Area { left: -225, top: 1242, width: 450, height: 151 }));
        assert_eq!((layout.width, layout.height), (940, 1413));
        assert_eq!(layout.page_at(0), 0);
        assert_eq!(layout.page_at(1241), 0);
        assert_eq!(layout.page_at(1242), 1);
        assert_eq!(layout.pages_in(0..1242), 0..1);
        assert_eq!(layout.pages_in(1220..1243), 1..2);
        assert_eq!(layout.pages_in(5000..6000), 2..2);
    }

    #[test]
    fn a_spot_stays_the_same_at_another_size() {
        let (small, big) = (layout(10_000, 0.5), layout(10_000, 13.));
        let spot = big.spot(-1000., big.height as f64 - 500.).unwrap();
        assert_eq!(spot.page, 9_999);
        let (x, y) = small.find(spot).unwrap();
        let back = small.spot(x, y).unwrap();
        assert!((back.x - spot.x).abs() < 1e-6 && (back.y - spot.y).abs() < 1e-6);
    }

    #[test]
    fn only_the_parts_seen() {
        let layout = layout(3, 5.);
        let all = Area { left: -5000, top: 0, width: 10_000, height: 4_100 };
        let parts: Vec<_> = layout.parts(0, &all).collect();
        assert_eq!(parts.len(), 8);
        let covered: i64 = parts.iter().map(|(_, at)| at.width * at.height).sum();
        assert_eq!(covered, 3000 * 4000);
        let (last, at) = parts[7];
        assert_eq!((last.left, last.top, last.width, last.height), (2048, 3072, 952, 928));
        assert_eq!((at.left, at.top), (-1500 + 2048, 10 + 3072));

        let seen = Area { left: -1500, top: 1100, width: 100, height: 100 };
        let parts: Vec<_> = layout.parts(0, &seen).map(|(part, _)| (part.left, part.top)).collect();
        assert_eq!(parts, [(0, 1024)]);
        assert_eq!(layout.parts(1, &seen).count(), 0);
        assert_eq!(layout.parts(9, &all).count(), 0);
    }
}
