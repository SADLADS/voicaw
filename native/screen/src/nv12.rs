//! Pictures from the system, as large and in the colours that a call sends. Off the graphics card, as that's where they come from here.

use std::sync::Arc;
use std::time::Instant;

use pic_scale::{
    ImageSize, ImageStore, ImageStoreMut, Resampling, ResamplingFunction, Scaler, ThreadingPolicy,
};
use yuv::{
    BufferStoreMut, YuvBiPlanarImageMut, YuvConversionMode, YuvRange, YuvStandardMatrix,
    bgra_to_yuv_nv12, rgba_to_yuv_nv12,
};

use crate::{Error, Picture, fitted};

/// Three colours, and one that isn't looked at.
pub const PIXEL: usize = 4;

/// Of the colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    BlueFirst,
    RedFirst,
}

type Size = (u32, u32);

/// Makes pictures smaller. It keeps what it needs for sizes it has had last.
#[derive(Default)]
pub struct Smaller(Option<(Size, Size, Arc<Resampling<u8, PIXEL>>)>);

impl Smaller {
    pub fn resize(
        &mut self,
        (from, to): (Size, Size),
        (pixels, row): (&[u8], usize),
        small: &mut [u8],
    ) -> Result<(), Error> {
        let known = self.0.take().filter(|(was, became, _)| (*was, *became) == (from, to));
        let sized = |(width, height): Size| (width as usize, height as usize);
        let ((width, height), (across, down)) = (sized(from), sized(to));
        let smaller = match known {
            Some((_, _, smaller)) => smaller,
            None => Scaler::new(ResamplingFunction::Bilinear)
                // The others have a call and a game to do.
                .set_threading_policy(ThreadingPolicy::Single)
                .plan_rgba_resampling(
                    ImageSize::new(width, height),
                    ImageSize::new(across, down),
                    false,
                )
                .map_err(why)?,
        };
        let from_it = ImageStore {
            buffer: pixels.into(),
            channels: PIXEL,
            width,
            height,
            stride: row,
            bit_depth: 0,
        };
        let mut to_it = ImageStoreMut::borrow(small, across, down).map_err(why)?;
        smaller.resample(&from_it, &mut to_it).map_err(why)?;
        self.0 = Some((from, to, smaller));
        Ok(())
    }
}

/// The last one that was drawn.
#[derive(Default)]
pub struct Drawing {
    size: Size,
    brightness: Vec<u8>,
    colour: Vec<u8>,
    smaller: Smaller,
    small: Vec<u8>,
    /// A part of something larger, by itself.
    alone: Vec<u8>,
}

fn why(error: impl ToString) -> Error {
    Error::Other(error.to_string())
}

impl Drawing {
    /// With how many bytes there are from one row to the next.
    pub fn draw(
        &mut self,
        (width, height): Size,
        (pixels, row, order): (&[u8], usize, Order),
        limit: Option<u32>,
    ) -> Result<(), Error> {
        // What makes the colours leaves out rows without a word when the last one isn't as long as the others.
        if pixels.len() < row * height as usize {
            let long = width as usize * PIXEL;
            if pixels.len() < row * (height as usize - 1) + long {
                return Err(Error::Other("part of a picture".into()));
            }
            let mut alone = std::mem::take(&mut self.alone);
            alone.clear();
            alone.extend(pixels.chunks(row).flat_map(|it| &it[..long.min(it.len())]));
            let drawn = self.draw((width, height), (&alone, long, order), limit);
            self.alone = alone;
            return drawn;
        }
        // A row too many is left out: made smaller by it, nothing would be sharp.
        let even = |length: u32| if length < 2 { length } else { length & !1 };
        let whole = (even(width), even(height));
        let size = fitted(whole, limit);
        if size != self.size {
            self.size = size;
            let (width, height) = (size.0 as usize, size.1 as usize);
            self.brightness.resize(width * height, 0);
            self.colour.resize(width * height / 2, 0);
        }
        if size == whole {
            return colours(size, (pixels, row, order), &mut self.brightness, &mut self.colour);
        }
        let mut small = std::mem::take(&mut self.small);
        small.resize(size.0 as usize * size.1 as usize * PIXEL, 0);
        self.smaller.resize((whole, size), (pixels, row), &mut small)?;
        self.small = small;
        let small = (&self.small[..], size.0 as usize * PIXEL, order);
        colours(size, small, &mut self.brightness, &mut self.colour)
    }

    /// `since` it was begun.
    pub fn give(&self, since: Instant, on_picture: &mut impl FnMut(Picture<'_>)) {
        let (width, height) = self.size;
        let row = width as usize;
        on_picture(Picture {
            width,
            height,
            brightness: &self.brightness,
            brightness_row: row,
            colour: &self.colour,
            colour_row: row,
            took: since.elapsed(),
        });
    }
}

fn colours(
    (width, height): Size,
    (pixels, row, order): (&[u8], usize, Order),
    brightness: &mut [u8],
    colour: &mut [u8],
) -> Result<(), Error> {
    let mut to = YuvBiPlanarImageMut {
        y_plane: BufferStoreMut::Borrowed(brightness),
        y_stride: width,
        uv_plane: BufferStoreMut::Borrowed(colour),
        uv_stride: width,
        width,
        height,
    };
    let how = (YuvRange::Limited, YuvStandardMatrix::Bt601, YuvConversionMode::Balanced);
    let change = match order {
        Order::BlueFirst => bgra_to_yuv_nv12,
        Order::RedFirst => rgba_to_yuv_nv12,
    };
    change(&mut to, pixels, row as u32, how.0, how.1, how.2).map_err(why)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// The left half red, the right half blue.
    fn halves((width, height): Size, row: usize) -> Vec<u8> {
        let mut pixels = vec![0; row * height as usize];
        for line in pixels.chunks_mut(row) {
            for x in 0..width as usize {
                let colour = if x < width as usize / 2 { [0, 0, 255, 0] } else { [255, 0, 0, 0] };
                line[x * PIXEL..][..PIXEL].copy_from_slice(&colour);
            }
        }
        pixels
    }

    #[test]
    fn it_has_the_right_size_and_colours() {
        let mut drawing = Drawing::default();
        for (size, limit, wanted) in [
            ((640, 480), None, (640, 480)),
            ((641, 481), None, (640, 480)),
            ((640, 480), Some(240), (320, 240)),
            ((1000, 300), Some(720), (1000, 300)),
            ((3, 700), Some(100), (2, 100)),
            ((1, 1), None, (2, 2)),
        ] {
            let row = size.0 as usize * PIXEL + 12;
            let pixels = halves(size, row);
            drawing.draw(size, (&pixels, row, Order::BlueFirst), limit).unwrap();
            let mut came = false;
            drawing.give(Instant::now(), &mut |it| {
                came = true;
                assert_eq!((it.width, it.height), wanted);
                if wanted.0 < 100 {
                    return;
                }
                let at = |x: u32| {
                    let colour = &it.colour[it.colour_row * 10 + x as usize / 2 * 2..];
                    [it.brightness[it.brightness_row * 20 + x as usize], colour[0], colour[1]]
                };
                for (x, right) in [(10, [82, 90, 240]), (wanted.0 - 10, [41, 240, 110])] {
                    let seen = at(x);
                    let is_right = seen.iter().zip(right).all(|(one, it)| one.abs_diff(it) <= 1);
                    assert!(is_right, "{size:?} at {x}: {seen:?}");
                }
            });
            assert!(came);
        }
    }

    #[test]
    fn it_leaves_nothing_out_of_a_part() {
        let mut drawing = Drawing::default();
        // The last row ends with it.
        let red = halves((400, 100), 2000);
        for limit in [None, Some(50)] {
            let part = (&red[..2000 * 99 + 100 * PIXEL], 2000, Order::BlueFirst);
            drawing.draw((100, 100), part, limit).unwrap();
            drawing.give(Instant::now(), &mut |it| {
                let is_red = |it: &u8| it.abs_diff(82) <= 1;
                assert!(it.brightness.iter().all(is_red), "{limit:?}: {:?}", it.brightness.last());
            });
        }
    }

    #[test]
    fn it_knows_which_colour_is_first() {
        let mut drawing = Drawing::default();
        let blue = [0, 0, 255, 0].repeat(16);
        drawing.draw((4, 4), (&blue, 16, Order::RedFirst), None).unwrap();
        drawing.give(Instant::now(), &mut |it| {
            assert_eq!((it.brightness[0], &it.colour[..2]), (41, &[240, 110][..]));
        });
    }
}
