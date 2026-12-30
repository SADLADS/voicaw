//! How a picture lies in the viewer (`imageZoom.js`): it's drawn `scale` times as large as it is, with its middle `x`
//! and `y` away from the middle of the room there is.

/// The most, unless it's shown larger to begin with.
pub const MOST: f32 = 8.;
/// With a key or a button.
pub const STEP: f32 = 1.5;

/// A width and a height.
pub type Extent = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}

/// The room there is, and how large the picture is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub room: Extent,
    pub picture: Extent,
}

impl Fit {
    /// Shows all of it. Small ones aren't made larger.
    fn scale(&self) -> f32 {
        let sides = [self.room.0, self.room.1, self.picture.0, self.picture.1];
        if sides.iter().any(|side| *side <= 0.) {
            return 1.;
        }
        (self.room.0 / self.picture.0).min(self.room.1 / self.picture.1).min(1.)
    }

    pub fn whole(&self) -> View {
        View { scale: self.scale(), x: 0., y: 0. }
    }

    pub fn is_zoomed(&self, view: &View) -> bool {
        view.scale > self.scale() * 1.001
    }

    /// As near to it as may be: nothing's empty beside what's larger than the room, and the rest is in the middle.
    pub fn within(&self, view: View) -> View {
        let least = self.scale();
        let scale = view.scale.clamp(least, MOST.max(least));
        let along = |at: f32, side: f32, room: f32| {
            let over = ((side * scale - room) / 2.).max(0.);
            at.clamp(-over, over)
        };
        View {
            scale,
            x: along(view.x, self.picture.0, self.room.0),
            y: along(view.y, self.picture.1, self.room.1),
        }
    }

    /// What's at `at`, from the middle of the room, stays there.
    pub fn zoomed(&self, view: &View, scale: f32, at: (f32, f32)) -> View {
        let least = self.scale();
        let scale = scale.clamp(least, MOST.max(least));
        let by = scale / view.scale;
        self.within(View { scale, x: at.0 - (at.0 - view.x) * by, y: at.1 - (at.1 - view.y) * by })
    }

    /// Pressed twice: as large as it is, or twice as large if that's what's shown, or all of it again.
    pub fn toggled(&self, view: &View, at: (f32, f32)) -> View {
        if self.is_zoomed(view) {
            return self.whole();
        }
        self.zoomed(view, (self.scale() * 2.).max(1.), at)
    }
}

/// A screen or camera that's shown as large as there's room, which is a scale of 1 (`useStreamZoom.js`). Unlike a picture
/// in the viewer, one that's still smaller than the room on a side may be off its middle there, so that what's under the
/// pointer stays from the first step on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub room: Extent,
    /// How large its pictures come. None before the first.
    pub natural: Option<Extent>,
}

impl Screen {
    pub const WHOLE: View = View { scale: 1., x: 0., y: 0. };

    pub fn is_zoomed(view: &View) -> bool {
        view.scale > 1.001
    }

    /// How large all of it's shown.
    pub fn whole(&self) -> Extent {
        let (Some((width, height)), (across, down)) = (self.natural, self.room) else {
            return self.room;
        };
        if [width, height, across, down].iter().any(|side| *side <= 0.) {
            return self.room;
        }
        let scale = (across / width).min(down / height);
        (width * scale, height * scale)
    }

    pub fn within(&self, view: View) -> View {
        let scale = view.scale.clamp(1., MOST);
        if !Self::is_zoomed(&View { scale, ..view }) {
            return Self::WHOLE;
        }
        let whole = self.whole();
        let along = |at: f32, side: f32, room: f32| {
            let most = (side * scale - room).abs() / 2.;
            at.clamp(-most, most)
        };
        View {
            scale,
            x: along(view.x, whole.0, self.room.0),
            y: along(view.y, whole.1, self.room.1),
        }
    }

    /// What's at `at`, from the middle of the room, stays there.
    pub fn zoomed(&self, view: &View, scale: f32, at: (f32, f32)) -> View {
        let scale = scale.clamp(1., MOST);
        let by = scale / view.scale;
        self.within(View { scale, x: at.0 - (at.0 - view.x) * by, y: at.1 - (at.1 - view.y) * by })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As high as half of the room.
    const WIDE: Screen = Screen { room: (800., 800.), natural: Some((1600., 800.)) };

    #[test]
    fn a_screen_stays_under_the_pointer_and_in_the_room() {
        assert_eq!(WIDE.whole(), (800., 400.));
        assert_eq!(Screen { natural: None, ..WIDE }.whole(), (800., 800.));
        let next = WIDE.zoomed(&Screen::WHOLE, 1.5, (100., 50.));
        assert_eq!(next, view(1.5, -50., -25.));
        // Its short side stays inside, and its long one leaves nothing empty.
        assert_eq!(WIDE.within(view(1.5, 900., 900.)), view(1.5, 200., 100.));
        assert_eq!(WIDE.within(view(4., -5000., -5000.)), view(4., -1200., -400.));
        assert_eq!(WIDE.within(view(1.0005, 50., 50.)), Screen::WHOLE);
        assert_eq!(WIDE.zoomed(&Screen::WHOLE, 90., (0., 0.)).scale, 8.);
    }

    const PHOTO: Fit = Fit { room: (1000., 800.), picture: (4000., 2000.) };
    const SMALL: Fit = Fit { room: (1000., 800.), picture: (100., 50.) };

    fn view(scale: f32, x: f32, y: f32) -> View {
        View { scale, x, y }
    }

    #[test]
    fn large_ones_are_fitted_and_small_ones_stay() {
        assert_eq!(PHOTO.whole(), view(0.25, 0., 0.));
        assert_eq!(SMALL.whole(), view(1., 0., 0.));
        // Before anything's known.
        assert_eq!(Fit { room: (0., 0.), ..PHOTO }.whole().scale, 1.);
    }

    #[test]
    fn it_is_never_smaller_than_fitted_or_too_large() {
        assert_eq!(PHOTO.within(view(0.01, 0., 0.)).scale, 0.25);
        assert_eq!(PHOTO.within(view(100., 0., 0.)).scale, 8.);
    }

    #[test]
    fn it_cannot_be_moved_past_its_edges() {
        // As wide as the room, and not as high.
        assert_eq!(PHOTO.within(view(0.25, 300., 200.)), view(0.25, 0., 0.));
        assert_eq!(PHOTO.within(view(1., 5000., -5000.)), view(1., 1500., -600.));
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let next = PHOTO.zoomed(&view(1., 0., 0.), 2., (200., -100.));
        assert_eq!(next.scale, 2.);
        let there = ((200. - next.x) / next.scale, (-100. - next.y) / next.scale);
        assert!((there.0 - 200.).abs() < 0.01 && (there.1 + 100.).abs() < 0.01, "{there:?}");
    }

    #[test]
    fn pressed_twice_it_is_as_large_as_it_is_and_back() {
        let near = PHOTO.toggled(&PHOTO.whole(), (0., 0.));
        assert_eq!(near.scale, 1.);
        assert!(PHOTO.is_zoomed(&near));
        assert_eq!(PHOTO.toggled(&near, (0., 0.)), PHOTO.whole());
        assert_eq!(SMALL.toggled(&SMALL.whole(), (0., 0.)).scale, 2.);
    }
}
