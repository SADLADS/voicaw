//! AVIF pictures, one that moves a frame at a time: as they're shown, with what's see-through.

use std::ffi::c_int;

use rsmpeg::avcodec::{AVCodec, AVCodecContext, AVPacket};
use rsmpeg::avutil::{AVDictionary, AVFrame};
use rsmpeg::ffi;
use voicaw_video::Size;

use crate::avif::{Avif, Colours, Frame, Layer};
use crate::picture::{Scaler, turned};

/// As the app has with its other pictures.
const MOST_ACROSS: u32 = 16_384;
const MOST_PIXELS: i64 = 80 << 20;

pub struct Made {
    /// Before it was made smaller.
    pub natural: Size,
    pub size: Size,
    /// Red, green, blue and how much of it is seen.
    pub pixels: Vec<u8>,
}

/// One of the two things a picture is made of, both of which are pictures.
struct Channel {
    decoder: AVCodecContext,
    scaler: Scaler,
}

pub struct Drawing {
    colour: Channel,
    /// Once there's any.
    seen: Option<Channel>,
    pub most: Size,
}

impl Drawing {
    pub fn new() -> Option<Self> {
        let most = Size { width: u32::MAX, height: u32::MAX };
        Some(Self { colour: Channel::new()?, seen: None, most })
    }

    /// Each needs those before it.
    pub fn make(&mut self, of: &Avif<'_>, frame: &Frame<'_>) -> Option<Made> {
        let turn = of.look.turn;
        let turn_size = |it: Size| {
            if turn.swap { Size { width: it.height, height: it.width } } else { it }
        };
        // It's cut by whole pixels, and put together of them, so it's made smaller later (by the app).
        let is_whole = frame.colour.grid.is_none()
            && frame.seen.as_ref().is_none_or(|seen| seen.grid.is_none())
            && of.look.cut.is_none();
        let most = turn_size(self.most);
        let fit = |size: Size| if is_whole { size.within(most) } else { size };
        let colours = of.look.colours;
        let (mut natural, mut size, mut pixels) = self.colour.layer(&frame.colour, colours, fit)?;
        let seen = match &frame.seen {
            Some(seen) => {
                if self.seen.is_none() {
                    self.seen = Some(Channel::new()?);
                }
                let (_, seen_size, seen) = self.seen.as_mut()?.layer(seen, None, |_| size)?;
                if seen_size != size {
                    return None;
                }
                Some(seen)
            }
            None => None,
        };
        finish(&mut pixels, seen.as_deref(), of.look.is_multiplied);
        if let Some(cut) = of.look.cut.and_then(|cut| part(cut, size)) {
            pixels = cut_out(&pixels, size, cut);
            size = cut;
            natural = size;
        }
        let pixels = turned(pixels, size, turn);
        Some(Made { natural: turn_size(natural), size: turn_size(size), pixels })
    }

    pub fn restart(&mut self) {
        self.colour.decoder.flush_buffers();
        if let Some(seen) = &mut self.seen {
            seen.decoder.flush_buffers();
        }
    }
}

impl Channel {
    #[allow(unsafe_code)]
    fn new() -> Option<Self> {
        let mut decoder = AVCodecContext::new(&*AVCodec::find_decoder_by_name(c"libdav1d")?);
        // SAFETY: a number of a decoder that's ours, and not open yet.
        unsafe { (*decoder.as_mut_ptr()).max_pixels = MOST_PIXELS };
        // Each comes out as soon as it's in.
        let options = AVDictionary::new(c"threads", c"auto", 0).set(c"max_frame_delay", c"1", 0);
        decoder.open(Some(options)).ok()?;
        Some(Self { decoder, scaler: Scaler::new()? })
    }

    fn decode(&mut self, data: &[u8], colours: Option<Colours>) -> Option<AVFrame> {
        self.decoder.send_packet(Some(&packet(data)?)).ok()?;
        let mut last = None;
        while let Ok(frame) = self.decoder.receive_frame() {
            last = Some(frame);
        }
        let mut frame = last?;
        colour(&mut frame, colours);
        Some(frame)
    }

    /// How big it is, how big it was made, and its pixels: blue, green, red and 255. One in tiles stays as
    /// big as it is.
    fn layer(
        &mut self,
        layer: &Layer<'_>,
        colours: Option<Colours>,
        fit: impl FnOnce(Size) -> Size,
    ) -> Option<(Size, Size, Vec<u8>)> {
        let Some(grid) = layer.grid else {
            let frame = self.decode(layer.tiles.first()?, colours)?;
            let natural = size(&frame)?;
            let size = fit(natural);
            return Some((natural, size, self.scaler.scale(&frame, size, Vec::new())?));
        };
        let whole = Size { width: grid.width, height: grid.height };
        let is_sensible = |size: Size| {
            let across = 1..=MOST_ACROSS;
            across.contains(&size.width)
                && across.contains(&size.height)
                && i64::from(size.width) * i64::from(size.height) <= MOST_PIXELS
        };
        if !is_sensible(whole) {
            return None;
        }
        let (width, height) = (whole.width as usize, whole.height as usize);
        let mut pixels = vec![0; width * height * 4];
        let mut first = None;
        for (at, tile) in layer.tiles.iter().enumerate() {
            let frame = self.decode(tile, colours)?;
            let one = size(&frame)?;
            if *first.get_or_insert(one) != one {
                return None;
            }
            let from = self.scaler.scale(&frame, one, Vec::new())?;
            let line = one.width as usize * 4;
            let left = at % grid.columns * line;
            let top = at / grid.columns * one.height as usize;
            let rows = pixels.chunks_exact_mut(width * 4).skip(top);
            for (row, from) in rows.zip(from.chunks_exact(line)) {
                let Some(row) = row.get_mut(left..) else { break };
                let length = line.min(row.len());
                row[..length].copy_from_slice(&from[..length]);
            }
        }
        Some((whole, whole, pixels))
    }
}

fn size(frame: &AVFrame) -> Option<Size> {
    let across = |it: c_int| u32::try_from(it).ok().filter(|it| (1..=MOST_ACROSS).contains(it));
    Some(Size { width: across(frame.width)?, height: across(frame.height)? })
}

#[allow(unsafe_code)]
fn packet(data: &[u8]) -> Option<AVPacket> {
    let mut packet = AVPacket::new();
    let length = c_int::try_from(data.len()).ok()?;
    // SAFETY: a new packet gets memory of its own for so many bytes, which are then written.
    unsafe {
        if ffi::av_new_packet(packet.as_mut_ptr(), length) < 0 {
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), packet.data, data.len());
    }
    Some(packet)
}

/// What the file says its numbers mean goes before what the picture says. What isn't said is as browsers have it.
#[allow(unsafe_code)]
fn colour(frame: &mut AVFrame, colours: Option<Colours>) {
    // SAFETY: numbers of a frame that's ours.
    unsafe {
        let frame = frame.as_mut_ptr();
        if let Some(colours) = colours {
            (*frame).color_primaries = colours.primaries;
            (*frame).color_trc = colours.transfer;
            (*frame).colorspace = colours.matrix;
            (*frame).color_range = colours.range;
        }
        if (*frame).colorspace == ffi::AVCOL_SPC_UNSPECIFIED {
            (*frame).colorspace = ffi::AVCOL_SPC_SMPTE170M;
        }
    }
}

/// From blue, green and red to red, green and blue, with what's seen of each.
fn finish(pixels: &mut [u8], seen: Option<&[u8]>, is_multiplied: bool) {
    let pixels = pixels.as_chunks_mut::<4>().0;
    let Some(seen) = seen else {
        return pixels.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    };
    for (pixel, seen) in pixels.iter_mut().zip(seen.as_chunks::<4>().0) {
        let seen = seen[1];
        let whole = |shade: u8| match (is_multiplied, seen) {
            (true, 1..) => {
                ((u32::from(shade) * 255 + u32::from(seen) / 2) / u32::from(seen)).min(255) as u8
            }
            _ => shade,
        };
        let [blue, green, red, _] = *pixel;
        *pixel = [whole(red), whole(green), whole(blue), seen];
    }
}

/// What's left of it. None if that isn't a part of it by whole pixels, or doesn't begin at its corner: browsers show all of
/// it then.
fn part(cut: [(i32, i32); 4], of: Size) -> Option<Size> {
    let whole = |(above, below): (i32, i32), of: u32| {
        let is_whole = below > 0 && above > 0 && above % below == 0;
        is_whole.then(|| (above / below) as u32).filter(|it| *it <= of)
    };
    let (width, height) = (whole(cut[0], of.width)?, whole(cut[1], of.height)?);
    // Twice as much, as the middle may be between two.
    let is_at_start = |of: u32, size: u32, (above, below): (i32, i32)| {
        below > 0 && i64::from(of - size) * i64::from(below) + i64::from(above) * 2 == 0
    };
    (is_at_start(of.width, width, cut[2]) && is_at_start(of.height, height, cut[3]))
        .then_some(Size { width, height })
}

fn cut_out(pixels: &[u8], of: Size, to: Size) -> Vec<u8> {
    let rows = pixels.chunks_exact(of.width as usize * 4).take(to.height as usize);
    rows.flat_map(|row| &row[..to.width as usize * 4]).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_whole_pixels_from_the_corner_only() {
        let size = Size { width: 160, height: 96 };
        let cut =
            |width, height, x, y| part([width, height, x, y], size).map(|it| (it.width, it.height));
        assert_eq!(cut((80, 1), (48, 1), (-40, 1), (-24, 1)), Some((80, 48)));
        assert_eq!(cut((81, 1), (96, 1), (-79, 2), (0, 1)), Some((81, 96)));
        assert_eq!(cut((80, 1), (48, 1), (0, 1), (0, 1)), None);
        assert_eq!(cut((161, 1), (96, 1), (1, 2), (0, 1)), None);
        assert_eq!(cut((80, 0), (48, 1), (0, 1), (0, 1)), None);
    }

    #[test]
    fn gives_back_the_colours_of_what_is_see_through() {
        let mut pixels = [10, 20, 100, 255, 1, 2, 3, 255];
        finish(&mut pixels, Some(&[128, 128, 128, 255, 0, 0, 0, 255]), true);
        assert_eq!(pixels, [199, 40, 20, 128, 3, 2, 1, 0]);
    }
}
