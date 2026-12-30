//! What a camera sends, made what a call sends: NV12.

use std::array::from_fn;
use std::io::Cursor;

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::Picture;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Nv12,
    /// All the brightness, then all the blue, then all the red.
    I420,
    /// Two pixels by turns: brightness, blue, brightness, red.
    Yuyv,
    /// The same, the colours first.
    Uyvy,
    Jpeg,
}

/// How pictures come.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Coming {
    pub kind: Kind,
    pub size: (u32, u32),
    /// Bytes from one row to the next, of the brightness or of all of it.
    pub row: usize,
}

/// The room for one, used again for the next.
#[derive(Default)]
pub(crate) struct Room {
    brightness: Vec<u8>,
    colour: Vec<u8>,
}

impl Room {
    /// None if it isn't all there.
    pub(crate) fn picture<'a>(&'a mut self, it: Coming, bytes: &'a [u8]) -> Option<Picture<'a>> {
        // An odd one's last row or column is left out.
        let (width, height) = (it.size.0 as usize & !1, it.size.1 as usize & !1);
        let size = (width as u32, height as u32);
        if width == 0 || height == 0 || (it.kind != Kind::Jpeg && it.row < width) {
            return None;
        }
        if it.kind == Kind::Nv12 {
            let whole = it.row.checked_mul(it.size.1 as usize)?;
            let (brightness, colour) = bytes.split_at_checked(whole)?;
            let is_whole = colour.len() >= it.row * (height / 2 - 1) + width;
            return is_whole.then_some(Picture { size, brightness, colour, row: it.row });
        }
        self.brightness.resize(width * height, 0);
        self.colour.resize(width * height / 2, 0);
        match it.kind {
            Kind::Nv12 => {}
            Kind::I420 => self.take_planes(it, bytes, width)?,
            Kind::Yuyv => self.take_pairs(it, bytes, width, [0, 1, 2, 3])?,
            Kind::Uyvy => self.take_pairs(it, bytes, width, [1, 0, 3, 2])?,
            Kind::Jpeg => self.take_jpeg(it.size, bytes, width)?,
        }
        Some(Picture { size, brightness: &self.brightness, colour: &self.colour, row: width })
    }

    fn take_planes(&mut self, it: Coming, bytes: &[u8], width: usize) -> Option<()> {
        let (rows, half) = (it.size.1 as usize, it.row / 2);
        let (brightness, colours) = bytes.split_at_checked(it.row.checked_mul(rows)?)?;
        let (blue, red) = colours.split_at_checked(half * rows.div_ceil(2))?;
        if red.len() < half * (rows / 2 - 1) + width / 2 {
            return None;
        }
        for (to, from) in self.brightness.chunks_exact_mut(width).zip(brightness.chunks(it.row)) {
            to.copy_from_slice(from.get(..width)?);
        }
        let from = blue.chunks(half).zip(red.chunks(half));
        for (to, (blue, red)) in self.colour.chunks_exact_mut(width).zip(from) {
            let from = blue.get(..width / 2)?.iter().zip(red.get(..width / 2)?);
            for (to, (blue, red)) in to.as_chunks_mut::<2>().0.iter_mut().zip(from) {
                *to = [*blue, *red];
            }
        }
        Some(())
    }

    /// `at`: where the first brightness, blue, the second brightness and red are among four bytes.
    fn take_pairs(&mut self, it: Coming, bytes: &[u8], width: usize, at: [usize; 4]) -> Option<()> {
        let height = self.brightness.len() / width;
        let row = |number: usize| bytes.get(number * it.row..)?.get(..width * 2);
        for (number, to) in self.brightness.chunks_exact_mut(width).enumerate() {
            for (to, from) in
                to.as_chunks_mut::<2>().0.iter_mut().zip(row(number)?.as_chunks::<4>().0)
            {
                *to = [from[at[0]], from[at[2]]];
            }
        }
        // Colour has as many rows as brightness: two become one.
        for (number, to) in self.colour.chunks_exact_mut(width).enumerate().take(height / 2) {
            let (upper, lower) = (row(number * 2)?, row(number * 2 + 1)?);
            let from = upper.as_chunks::<4>().0.iter().zip(lower.as_chunks::<4>().0);
            for (to, (upper, lower)) in to.as_chunks_mut::<2>().0.iter_mut().zip(from) {
                *to = [1, 3].map(|it| upper[at[it]].midpoint(lower[at[it]]));
            }
        }
        Some(())
    }

    /// A JPEG's brightness and colours go from 0 to 255.
    fn take_jpeg(&mut self, size: (u32, u32), bytes: &[u8], width: usize) -> Option<()> {
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::YCbCr);
        let mut decoder = JpegDecoder::new_with_options(Cursor::new(bytes), options);
        let pixels = decoder.decode().ok()?;
        let (wide, high) = (size.0 as usize, size.1 as usize);
        if decoder.dimensions() != Some((wide, high)) || pixels.len() != wide * high * 3 {
            return None;
        }
        let brightness: [u8; 256] = from_fn(|it| (16 + (it * 219 + 127) / 255) as u8);
        // Times four, as it's the sum of four.
        let colour = |sum: u16| (16 + (u32::from(sum) * 224 + 510) / 1020) as u8;
        let rows = pixels.chunks_exact(wide * 3);
        for (to, from) in self.brightness.chunks_exact_mut(width).zip(rows) {
            for (to, from) in to.iter_mut().zip(from.as_chunks::<3>().0) {
                *to = brightness[usize::from(from[0])];
            }
        }
        for (to, rows) in self.colour.chunks_exact_mut(width).zip(pixels.chunks_exact(wide * 6)) {
            let (upper, lower) = rows.split_at(wide * 3);
            let from = upper.as_chunks::<6>().0.iter().zip(lower.as_chunks::<6>().0);
            for (to, (upper, lower)) in to.as_chunks_mut::<2>().0.iter_mut().zip(from) {
                let sum = |at: usize| {
                    [upper[at], upper[at + 3], lower[at], lower[at + 3]].map(u16::from).iter().sum()
                };
                *to = [colour(sum(1)), colour(sum(2))];
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

    use super::*;

    const SIZE: (u32, u32) = (6, 4);

    /// Its brightness goes up by one with each pixel; it's blue to the left and red to the right.
    fn wanted() -> (Vec<u8>, Vec<u8>) {
        let colour = [[200, 60], [128, 128], [60, 200]].concat();
        ((100..124).collect(), [colour.clone(), colour].concat())
    }

    /// `row`: with more in it than the picture.
    fn becomes(kind: Kind, row: usize, bytes: &[u8]) {
        let mut room = Room::default();
        let coming = Coming { kind, size: SIZE, row };
        let picture = room.picture(coming, bytes).unwrap();
        assert_eq!(picture.size, SIZE);
        let rows = |plane: &[u8]| {
            plane.chunks(picture.row).flat_map(|row| row[..6].to_vec()).collect::<Vec<_>>()
        };
        assert_eq!((rows(picture.brightness), rows(picture.colour)), wanted(), "{kind:?}");
        // The end's missing.
        assert!(room.picture(coming, &bytes[..bytes.len() - 6]).is_none(), "{kind:?}");
        assert!(room.picture(coming, &[]).is_none(), "{kind:?}");
    }

    #[test]
    fn each_kind_becomes_the_same() {
        let (brightness, colour) = wanted();
        let padded = |plane: &[u8], row: usize, to: usize| {
            let rows = plane.chunks(row).map(|it| [it, &vec![0; to - row]].concat());
            rows.collect::<Vec<_>>().concat()
        };
        let whole = [padded(&brightness, 6, 8), padded(&colour, 6, 8)].concat();
        becomes(Kind::Nv12, 8, &whole[..whole.len() - 2]);
        let of = |which: usize| colour.iter().skip(which).step_by(2).copied().collect::<Vec<_>>();
        let planes =
            [padded(&brightness, 6, 8), padded(&of(0), 3, 4), padded(&of(1), 3, 4)].concat();
        becomes(Kind::I420, 8, &planes);
        for (kind, order) in [(Kind::Yuyv, [0, 2, 1, 3]), (Kind::Uyvy, [2, 0, 3, 1])] {
            let pairs = (0..12).flat_map(|pair| {
                let (row, across) = (pair / 3, pair % 3);
                let from = (row / 2 * 3 + across) * 2;
                let all = [
                    brightness[pair * 2],
                    brightness[pair * 2 + 1],
                    colour[from],
                    colour[from + 1],
                ];
                order.map(|it| all[it])
            });
            becomes(kind, 16, &padded(&pairs.collect::<Vec<_>>(), 12, 16));
        }
    }

    #[test]
    fn a_jpeg_does_too() {
        // Red, as cameras send it: colour for every other pixel.
        let (width, height) = (64u16, 48u16);
        let pixels = [255, 0, 0].repeat(usize::from(width) * usize::from(height));
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, 90);
        encoder.set_sampling_factor(SamplingFactor::F_2_1);
        encoder.encode(&pixels, width, height, ColorType::Rgb).unwrap();
        let is_red = |file: &[u8]| {
            let size = (width.into(), height.into());
            let mut room = Room::default();
            let picture = room.picture(Coming { kind: Kind::Jpeg, size, row: 0 }, file).unwrap();
            let near = |plane: &[u8], wanted: [u8; 2]| {
                let mut both = plane.chunks(2);
                both.all(|it| it[0].abs_diff(wanted[0]) < 3 && it[1].abs_diff(wanted[1]) < 3)
            };
            assert_eq!(picture.brightness.len(), picture.colour.len() * 2);
            assert!(near(picture.brightness, [81, 81]) && near(picture.colour, [90, 240]));
        };
        is_red(&file);
        // Cameras leave out how its numbers are written, as it's always the same.
        let mut bare = file[..2].to_vec();
        let mut at = 2;
        while file[at + 1] != 0xda {
            let end = at + 2 + usize::from(u16::from_be_bytes([file[at + 2], file[at + 3]]));
            if file[at + 1] != 0xc4 {
                bare.extend(&file[at..end]);
            }
            at = end;
        }
        bare.extend(&file[at..]);
        assert!(bare.len() < file.len());
        is_red(&bare);
        // Another size than was agreed on.
        let other = Coming { kind: Kind::Jpeg, size: (32, 48), row: 0 };
        assert!(Room::default().picture(other, &file).is_none());
    }
}
