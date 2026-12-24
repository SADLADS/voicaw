//! The app's icon at any size, with a red dot on it while something's unread.

use std::sync::LazyLock;

use crate::Picture;

static LARGE: LazyLock<Picture> = LazyLock::new(|| {
    let file: &[u8] = include_bytes!("../../../electron/assets/icon.png");
    let read = || {
        let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info().ok()?;
        let mut pixels = vec![0; reader.output_buffer_size()?];
        let about = reader.next_frame(&mut pixels).ok()?;
        (about.color_type == png::ColorType::Rgba).then_some(Picture {
            width: about.width,
            height: about.height,
            pixels,
        })
    };
    read().expect("the icon is part of the program")
});

const DOT: [u8; 4] = [0xed, 0x42, 0x45, 255];

pub(crate) fn icon(size: u32, dot: bool) -> Picture {
    let mut icon = smaller(&LARGE, size);
    if dot {
        paint_dot(&mut icon, 0.3);
    }
    icon
}

/// Only the dot, for where the system puts it on the icon itself.
#[cfg(any(windows, test))]
pub(crate) fn dot(size: u32) -> Picture {
    let mut dot =
        Picture { width: size, height: size, pixels: vec![0; (size * size * 4) as usize] };
    paint_dot(&mut dot, 0.5);
    dot
}

/// Square, each pixel the average of those it covers.
fn smaller(large: &Picture, size: u32) -> Picture {
    let scale = large.width as f32 / size as f32;
    // Which pixels a new one covers, and how much of each.
    let covers = |at: u32| {
        let (from, to) = (at as f32 * scale, (at + 1) as f32 * scale);
        (from as u32..(to.ceil() as u32).min(large.width))
            .map(move |it| (it, (to.min(it as f32 + 1.) - from.max(it as f32)).max(0.)))
    };
    let pixel = |at: u32| {
        let mut sum = [0.; 4];
        for (y, down) in covers(at / size) {
            for (x, across) in covers(at % size) {
                let from = ((y * large.width + x) * 4) as usize;
                let part: [u8; 4] = std::array::from_fn(|it| large.pixels[from + it]);
                let solid = f32::from(part[3]) * down * across;
                // What can't be seen has no say in the colour.
                for (sum, colour) in sum.iter_mut().zip(&part[..3]) {
                    *sum += f32::from(*colour) * solid;
                }
                sum[3] += solid;
            }
        }
        let solid = sum[3].max(f32::MIN_POSITIVE);
        let colour = |it: usize| (sum[it] / solid).round() as u8;
        [colour(0), colour(1), colour(2), (sum[3] / (scale * scale)).round() as u8]
    };
    Picture { width: size, height: size, pixels: (0..size * size).flat_map(pixel).collect() }
}

/// In the bottom right corner, `share` of the icon's size from its middle to its edge.
fn paint_dot(icon: &mut Picture, share: f32) {
    let size = icon.width as f32;
    let radius = size * share;
    let middle = size - radius;
    for (at, pixel) in icon.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (at as u32 % icon.width, at as u32 / icon.width);
        let away = (x as f32 + 0.5 - middle).hypot(y as f32 + 0.5 - middle);
        if away <= radius - 1. {
            *pixel = DOT;
        } else if away <= radius + 1. {
            // A ring around it, so it stands off the icon.
            pixel[3] = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(icon: &Picture, x: u32, y: u32) -> [u8; 4] {
        let from = ((y * icon.width + x) * 4) as usize;
        std::array::from_fn(|it| icon.pixels[from + it])
    }

    #[test]
    fn is_the_average_of_what_it_covers() {
        // Red beside something that can't be seen, over white.
        let pixels = [[200, 0, 0, 255], [0, 0, 0, 0], [255; 4], [255; 4]].concat();
        let one = smaller(&Picture { width: 2, height: 2, pixels }, 1);
        assert_eq!(one.pixels, [237, 170, 170, 191]);
        assert_eq!(smaller(&LARGE, LARGE.width).pixels, LARGE.pixels);
    }

    #[test]
    fn has_a_dot_in_its_corner() {
        let (plain, dotted) = (icon(22, false), icon(22, true));
        assert_eq!(plain.pixels.len(), 22 * 22 * 4);
        assert_eq!(at(&dotted, 15, 15), DOT);
        assert_eq!(at(&dotted, 5, 11), at(&plain, 5, 11));
        assert_eq!(at(&dotted, 8, 15)[3], 0);
        assert_eq!((at(&dot(16), 8, 8), at(&dot(16), 0, 0)[3]), (DOT, 0));
    }
}
