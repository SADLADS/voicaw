//! Somebody's picture, made ready for the screen.

use livekit::webrtc::native::yuv_helper::i420_to_argb;
use livekit::webrtc::prelude::{I420Buffer, VideoBuffer};

/// The room there is for a picture, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Space {
    pub width: u32,
    pub height: u32,
    /// All of it's filled, and what doesn't fit cut off; or else all of the picture is seen.
    pub is_filled: bool,
}

pub struct Drawn {
    /// How large it came.
    pub natural: (u32, u32),
    pub size: (u32, u32),
    /// Rows from the top, each pixel blue, green, red and how much of it is seen.
    pub pixels: Vec<u8>,
}

impl Space {
    /// How large a picture's to be there: never larger than it is.
    pub fn fits(self, (width, height): (u32, u32)) -> (u32, u32) {
        let across = f64::from(self.width) / f64::from(width.max(1));
        let down = f64::from(self.height) / f64::from(height.max(1));
        let scale = if self.is_filled { across.max(down) } else { across.min(down) };
        let sized = |side: u32| (f64::from(side) * scale.min(1.)).round().max(1.) as u32;
        (sized(width), sized(height))
    }
}

impl Drawn {
    /// May take some milliseconds.
    pub fn of(picture: &mut I420Buffer, space: Space) -> Self {
        let natural = (picture.width(), picture.height());
        let size = space.fits(natural);
        let (width, height) = size;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        let mut put = |from: &I420Buffer| {
            let ((luma, blue, red), rows) = (from.data(), from.strides());
            // Its name is how they'd be in one number.
            i420_to_argb(
                luma,
                rows.0,
                blue,
                rows.1,
                red,
                rows.2,
                &mut pixels,
                width * 4,
                width as i32,
                height as i32,
            );
        };
        if size == natural {
            put(picture);
        } else {
            put(&picture.scale(width as i32, height as i32));
        }
        Self { natural, size, pixels }
    }

    /// Left is right, as in a mirror.
    pub fn mirrored(mut self) -> Self {
        for row in self.pixels.chunks_exact_mut(self.size.0 as usize * 4) {
            row.as_chunks_mut::<4>().0.reverse();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_as_large_as_there_is_room() {
        let space = |width, height, is_filled| Space { width, height, is_filled };
        let screen = (1920, 1080);
        assert_eq!(space(960, 900, false).fits(screen), (960, 540));
        assert_eq!(space(960, 900, true).fits(screen), (1600, 900));
        assert_eq!(space(4000, 4000, false).fits(screen), screen);
        assert_eq!(space(0, 0, false).fits(screen), (1, 1));
    }

    #[test]
    fn a_mirror_changes_the_sides() {
        let pixels = [[1; 4], [2; 4], [3; 4], [4; 4], [5; 4], [6; 4]].concat();
        let drawn = Drawn { natural: (3, 2), size: (3, 2), pixels }.mirrored();
        let firsts: Vec<_> = drawn.pixels.chunks(4).map(|it| it[0]).collect();
        assert_eq!(firsts, [3, 2, 1, 6, 5, 4]);
    }

    #[test]
    fn it_has_its_colours() {
        let mut picture = I420Buffer::new(64, 32);
        let (luma, blue, red) = picture.data_mut();
        // Red, as television has it.
        luma.fill(81);
        blue.fill(90);
        red.fill(240);
        for (width, size) in [(64, (64, 32)), (32, (32, 16))] {
            let space = Space { width, height: 32, is_filled: false };
            let drawn = Drawn::of(&mut picture, space);
            assert_eq!((drawn.natural, drawn.size), ((64, 32), size));
            assert_eq!(drawn.pixels.len(), (size.0 * size.1 * 4) as usize);
            for pixel in drawn.pixels.chunks(4) {
                assert!(
                    pixel[0] < 5 && pixel[1] < 5 && pixel[2] > 250 && pixel[3] == 255,
                    "{pixel:?}"
                );
            }
        }
    }
}
