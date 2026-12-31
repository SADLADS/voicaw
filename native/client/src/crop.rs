//! Where a picture is behind the frame that it's cut out by (`imageCrop.js`). Everything's in widths of that frame.

pub const MOST_ZOOM: f32 = 5.;

/// How much of the picture is seen, and which.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    /// The picture's width and height, for a shorter side of 1.
    size: (f32, f32),
    /// At 1 its shorter side just fills the frame.
    zoom: f32,
    /// Where its top left corner is, from the frame's.
    at: (f32, f32),
}

impl Crop {
    /// All that fits, from the middle.
    pub fn new(width: f32, height: f32) -> Self {
        let shorter = width.min(height);
        let size = (width / shorter, height / shorter);
        Self { size, zoom: 1., at: ((1. - size.0) / 2., (1. - size.1) / 2.) }
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    fn drawn(&self) -> (f32, f32) {
        (self.size.0 * self.zoom, self.size.1 * self.zoom)
    }

    /// Left, top, width and height of all of the picture.
    pub fn place(&self) -> [f32; 4] {
        let (width, height) = self.drawn();
        [self.at.0, self.at.1, width, height]
    }

    /// There's never a gap in the frame.
    fn put(&mut self, at: (f32, f32)) {
        let (width, height) = self.drawn();
        self.at = (at.0.clamp(1. - width, 0.), at.1.clamp(1. - height, 0.));
    }

    pub fn move_by(&mut self, across: f32, down: f32) {
        self.put((self.at.0 + across, self.at.1 + down));
    }

    /// What's under `around`, a place in the frame, stays there as far as it can.
    pub fn set_zoom(&mut self, zoom: f32, around: (f32, f32)) {
        let before = self.zoom;
        self.zoom = zoom.clamp(1., MOST_ZOOM);
        let by = self.zoom / before;
        let along = |at: f32, around: f32| around - (around - at) * by;
        self.put((along(self.at.0, around.0), along(self.at.1, around.1)));
    }

    /// Left, top and side of what's in the frame, in pixels of the picture whose shorter side has `shorter`.
    pub fn cut(&self, shorter: f32) -> [f32; 3] {
        let by = shorter / self.zoom;
        [-self.at.0 * by, -self.at.1 * by, by]
    }
}

/// The middle of the frame.
pub const MIDDLE: (f32, f32) = (0.5, 0.5);

impl Crop {
    /// The same in parts of the picture: from where, and how wide and high.
    pub fn part(&self) -> [f32; 4] {
        let [left, top, width, height] = self.place();
        [(-left / width).max(0.), (-top / height).max(0.), 1. / width, 1. / height]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_near(one: &[f32], other: &[f32]) {
        let is_near = one.iter().zip(other).all(|(one, other)| (one - other).abs() < 1e-4);
        assert!(is_near, "{one:?} isn't {other:?}");
    }

    #[test]
    fn it_starts_in_the_middle() {
        let crop = Crop::new(400., 200.);
        is_near(&crop.place(), &[-0.5, 0., 2., 1.]);
        is_near(&crop.cut(200.), &[100., 0., 200.]);
        is_near(&crop.part(), &[0.25, 0., 0.5, 1.]);
        is_near(&Crop::new(100., 300.).place(), &[0., -1., 1., 3.]);
    }

    #[test]
    fn it_always_fills_the_frame() {
        let mut crop = Crop::new(400., 200.);
        crop.move_by(3., 3.);
        is_near(&crop.place(), &[0., 0., 2., 1.]);
        crop.move_by(-9., -9.);
        is_near(&crop.place(), &[-1., 0., 2., 1.]);
        crop.set_zoom(2., MIDDLE);
        crop.move_by(-9., 9.);
        crop.set_zoom(0.1, MIDDLE);
        assert_eq!(crop.zoom(), 1.);
        let [left, top, width, height] = crop.place();
        assert!(left <= 0. && top <= 0. && left + width >= 1. && top + height >= 1.);
        crop.set_zoom(99., MIDDLE);
        assert_eq!(crop.zoom(), MOST_ZOOM);
    }

    #[test]
    fn it_zooms_where_the_pointer_is() {
        let mut crop = Crop::new(100., 100.);
        crop.set_zoom(2., (0.25, 0.75));
        // What was at a quarter from the left and three from the top is still there.
        is_near(&crop.place(), &[-0.25, -0.75, 2., 2.]);
        is_near(&crop.cut(100.), &[12.5, 37.5, 50.]);
        crop.set_zoom(4., MIDDLE);
        is_near(&crop.cut(100.), &[25., 50., 25.]);
    }
}
