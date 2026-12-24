//! Decoding pictures, with the graphics card where it can, and making them as they're shown: the right
//! size, way up and colours.

use std::collections::VecDeque;
use std::ptr::NonNull;
use std::{mem, slice};

use rsmpeg::avcodec::{AVCodec, AVCodecContext, AVPacket};
use rsmpeg::avformat::AVStreamRef;
use rsmpeg::avutil::{AVDictionary, AVFrame, AVHWDeviceContext};
use rsmpeg::error::RsmpegError;
use rsmpeg::ffi;
use voicaw_video::{Picture, Size};

use crate::bright::Bright;
use crate::source::{Time, duration, time};

#[cfg(windows)]
const GRAPHICS_CARD: ffi::AVHWDeviceType = ffi::AV_HWDEVICE_TYPE_D3D11VA;
#[cfg(not(windows))]
const GRAPHICS_CARD: ffi::AVHWDeviceType = ffi::AV_HWDEVICE_TYPE_VAAPI;

/// Smaller ones are little work, and quicker to start without it.
const WORTH_IT: i32 = 1280 * 720;

/// The scaler works on this many bytes at once, and may write some past the end.
const PADDING: usize = 64;

/// How a picture is to be turned: `swap` puts what goes across down first.
#[derive(Clone, Copy, Default)]
struct Turn {
    swap: bool,
    flip_x: bool,
    flip_y: bool,
}

/// It can't do these after all.
pub struct NoGraphicsCard;

pub struct Pictures {
    pub index: usize,
    clock: ffi::AVRational,
    decoder: AVCodecContext,
    graphics_card: bool,
    /// It has failed: the rest without it.
    failed: bool,
    #[cfg(unix)]
    smaller: Option<crate::smaller::Smaller>,
    scaler: Scaler,
    spare: Vec<u8>,
    turn: Turn,
    size: Size,
    most: Size,
    /// Where to go on from: the first to show is the one at this time.
    from: Option<Time>,
    /// The last one from before `from`: shown if the next is after it.
    before: Option<(Time, AVFrame)>,
    waiting: VecDeque<(Time, AVFrame)>,
    shown: Option<Time>,
    /// Since then, for being late.
    left_out: usize,
    /// The last one's, for one that doesn't say when it is.
    last: Time,
}

impl Pictures {
    pub fn open(index: usize, stream: &AVStreamRef<'_>, graphics_card: bool) -> Option<Self> {
        let parameters = stream.codecpar();
        let big = parameters.width.saturating_mul(parameters.height) >= WORTH_IT;
        let with_it = || open_decoder(stream, true).map(|decoder| (decoder, true));
        let (decoder, graphics_card) = (graphics_card && big)
            .then(with_it)
            .flatten()
            .or_else(|| Some((open_decoder(stream, false)?, false)))?;
        let turn = turn(stream);
        Some(Self {
            index,
            clock: stream.time_base,
            decoder,
            graphics_card,
            failed: false,
            #[cfg(unix)]
            smaller: None,
            scaler: Scaler::new()?,
            spare: Vec::new(),
            turn,
            size: shown(parameters.width, parameters.height, stream.sample_aspect_ratio, turn)?,
            most: Size { width: u32::MAX, height: u32::MAX },
            from: None,
            before: None,
            waiting: VecDeque::new(),
            shown: None,
            left_out: 0,
            last: 0,
        })
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn fit(&mut self, most: Size) {
        self.most = most;
    }

    /// From here on only with the processor. False if that can't either.
    pub fn without_graphics_card(&mut self, stream: &AVStreamRef<'_>) -> bool {
        let Some(decoder) = open_decoder(stream, false) else { return false };
        self.decoder = decoder;
        self.graphics_card = false;
        self.failed = false;
        self.before = None;
        self.waiting.clear();
        true
    }

    pub fn restart(&mut self, from: Time) {
        self.decoder.flush_buffers();
        self.from = Some(from);
        self.before = None;
        self.waiting.clear();
        self.shown = None;
        self.last = from;
    }

    /// The last that was shown.
    pub fn shown(&self) -> Option<Time> {
        self.shown
    }

    /// `None` at the end. What's damaged is left out, as in a browser.
    pub fn give(&mut self, packet: Option<&AVPacket>) {
        self.failed |= self.decoder.send_packet(packet).is_err();
    }

    /// Whether the first since `restart` is there, and it isn't too late: one that can be decoded without
    /// those before it isn't always shown before those after it. `None` if more has to be read.
    pub fn found(&mut self, start: Time) -> Result<Option<bool>, NoGraphicsCard> {
        let from = self.from;
        let Some(first) = self.next(start)? else { return Ok(None) };
        let in_time = from.is_none_or(|from| first.0 <= from);
        self.waiting.push_front(first);
        Ok(Some(in_time))
    }

    /// The next one, if there's one before more has to be read.
    /// It leaves out a few from before `from`.
    pub fn piece(&mut self, start: Time, from: Time) -> Result<Option<Picture>, NoGraphicsCard> {
        // Some are shown, however late.
        const MOST: usize = 10;
        while let Some((at, frame)) = self.next(start)? {
            // After changing decoders, those that were shown come again.
            if self.shown.is_some_and(|shown| at <= shown) {
                continue;
            }
            if at < from && self.left_out < MOST {
                self.left_out += 1;
                continue;
            }
            match self.make(&frame) {
                Some((size, pixels)) => {
                    self.shown = Some(at);
                    self.left_out = 0;
                    return Ok(Some(Picture { at: duration(at), size, pixels }));
                }
                None if self.graphics_card => return Err(NoGraphicsCard),
                None => {}
            }
        }
        Ok(None)
    }

    fn next(&mut self, start: Time) -> Result<Option<(Time, AVFrame)>, NoGraphicsCard> {
        loop {
            if self.graphics_card && self.failed {
                return Err(NoGraphicsCard);
            }
            let next = match self.waiting.pop_front() {
                Some(waiting) => Some(waiting),
                None => match self.decoder.receive_frame() {
                    Ok(frame) => {
                        let at = time(frame.best_effort_timestamp, self.clock);
                        self.last = at.map_or(self.last, |at| at - start);
                        Some((self.last, frame))
                    }
                    Err(RsmpegError::DecoderFlushedError) => None,
                    Err(RsmpegError::DecoderDrainError) => return Ok(None),
                    Err(_) if self.graphics_card => return Err(NoGraphicsCard),
                    Err(_) => return Ok(None),
                },
            };
            let found = match (next, self.before.take()) {
                (Some(early), _) if self.from.is_some_and(|from| early.0 < from) => {
                    self.before = Some(early);
                    continue;
                }
                (Some(next), Some(before)) if self.from.is_some_and(|from| next.0 > from) => {
                    self.waiting.push_back(next);
                    before
                }
                (Some(next), _) => next,
                // Nothing after it: the last one stays.
                (None, Some(before)) => before,
                (None, None) => return Ok(None),
            };
            self.from = None;
            return Ok(Some(found));
        }
    }

    /// Made smaller by the graphics card, if that's worth it and it can.
    #[cfg(unix)]
    fn smaller(&mut self, frame: &AVFrame, to: Size) -> Option<AVFrame> {
        // Its colours come in twos, so its sizes do. The scaler does the last pixel.
        let to =
            Size { width: to.width.next_multiple_of(2), height: to.height.next_multiple_of(2) };
        let (width, height) = (frame.width as u32, frame.height as u32);
        if to.width >= width && to.height >= height {
            return None;
        }
        crate::smaller::Smaller::scale(&mut self.smaller, frame, to)
    }

    fn make(&mut self, frame: &AVFrame) -> Option<(Size, Vec<u8>)> {
        let ratio = frame.sample_aspect_ratio;
        let size = shown(frame.width, frame.height, ratio, self.turn)?.within(self.most);
        let lying =
            if self.turn.swap { Size { width: size.height, height: size.width } } else { size };
        let mut here = AVFrame::new();
        let frame = if frame.hw_frames_ctx.is_null() {
            frame
        } else {
            #[cfg(unix)]
            let smaller = self.smaller(frame, lying);
            #[cfg(unix)]
            let frame = smaller.as_ref().unwrap_or(frame);
            here.hwframe_transfer_data(frame).ok()?;
            copy_properties(&mut here, frame);
            &here
        };
        let pixels = self.scaler.scale(frame, lying, mem::take(&mut self.spare))?;
        Some((size, turned(pixels, lying, self.turn)))
    }

    /// One that's been shown: its memory is for the next.
    pub fn done_with(&mut self, pixels: Vec<u8>) {
        self.spare = pixels;
    }
}

fn open_decoder(stream: &AVStreamRef<'_>, graphics_card: bool) -> Option<AVCodecContext> {
    let parameters = stream.codecpar();
    let codec = match parameters.codec_id {
        // FFmpeg's own only works with a graphics card.
        ffi::AV_CODEC_ID_AV1 => {
            AVCodec::find_decoder_by_name(if graphics_card { c"av1" } else { c"libdav1d" })?
        }
        id => AVCodec::find_decoder(id)?,
    };
    let mut decoder = AVCodecContext::new(&codec);
    decoder.apply_codecpar(&parameters).ok()?;
    decoder.set_pkt_timebase(stream.time_base);
    let options = if graphics_card {
        decoder.set_hw_device_ctx(AVHWDeviceContext::create(GRAPHICS_CARD, None, None, 0).ok()?);
        // Two are kept here, and there's a fixed number of them.
        AVDictionary::new(c"threads", c"1", 0).set(c"extra_hw_frames", c"4", 0)
    } else {
        AVDictionary::new(c"threads", c"auto", 0)
    };
    decoder.open(Some(options)).ok()?;
    Some(decoder)
}

/// How big it's shown: some files have pixels that aren't square.
fn shown(width: i32, height: i32, pixel: ffi::AVRational, turn: Turn) -> Option<Size> {
    const MOST: i64 = 16_384;
    let (width, height) = (i64::from(width), i64::from(height));
    let wide = if pixel.num > 0 && pixel.den > 0 {
        width * i64::from(pixel.num) / i64::from(pixel.den)
    } else {
        width
    };
    let sensible = 1..=MOST;
    if !sensible.contains(&wide) || !sensible.contains(&height) {
        return None;
    }
    let (width, height) = (wide as u32, height as u32);
    Some(if turn.swap { Size { width: height, height: width } } else { Size { width, height } })
}

/// Phones film lying down and say how to turn it.
fn turn(stream: &AVStreamRef<'_>) -> Turn {
    let Some([a, b, c, d]) = matrix(stream) else { return Turn::default() };
    if a.unsigned_abs() >= b.unsigned_abs() {
        Turn { swap: false, flip_x: a < 0, flip_y: d < 0 }
    } else {
        Turn { swap: true, flip_x: c < 0, flip_y: b < 0 }
    }
}

/// Where a pixel goes: x to `a x + c y`, y to `b x + d y`.
#[allow(unsafe_code)]
fn matrix(stream: &AVStreamRef<'_>) -> Option<[i32; 4]> {
    let parameters = stream.codecpar();
    // SAFETY: the list and its length are the stream's own; what's found is only read while it's there, and
    // `av_display_matrix`es are nine 32-bit numbers, which is checked.
    unsafe {
        let found = ffi::av_packet_side_data_get(
            parameters.coded_side_data,
            parameters.nb_coded_side_data,
            ffi::AV_PKT_DATA_DISPLAYMATRIX,
        );
        let found = found.as_ref().filter(|found| found.size >= 9 * size_of::<i32>())?;
        let numbers = found.data.cast::<[i32; 9]>().read_unaligned();
        Some([numbers[0], numbers[1], numbers[3], numbers[4]])
    }
}

fn turned(pixels: Vec<u8>, from: Size, turn: Turn) -> Vec<u8> {
    let Turn { swap, flip_x, flip_y } = turn;
    if !swap && !flip_x && !flip_y {
        return pixels;
    }
    let (width, height) = (from.width as usize, from.height as usize);
    let (across, down) = if swap { (height, width) } else { (width, height) };
    let old = pixels.as_chunks::<4>().0;
    let mut new = vec![0; pixels.len()];
    let rows = new.chunks_exact_mut(across * 4).enumerate();
    for (y, row) in rows {
        let y = if flip_y { down - 1 - y } else { y };
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = if flip_x { across - 1 - x } else { x };
            *pixel = if swap { old[x * width + y] } else { old[y * width + x] };
        }
    }
    new
}

#[allow(unsafe_code)]
fn copy_properties(to: &mut AVFrame, from: &AVFrame) {
    // SAFETY: both are whole frames. It fails only for want of memory, and the colours may be wrong then.
    unsafe {
        ffi::av_frame_copy_props(to.as_mut_ptr(), from.as_ptr());
    }
}

/// Makes pictures the right size and colours. (`rsmpeg`'s own doesn't do the colours.)
struct Scaler {
    context: NonNull<ffi::SwsContext>,
    bright: Option<Bright>,
    /// What's made on the way.
    colours: [Vec<u8>; 2],
    bright_pixels: Vec<u8>,
}

impl Scaler {
    #[allow(unsafe_code)]
    fn new() -> Option<Self> {
        // SAFETY: it's a new one, and nobody else's.
        let context = unsafe {
            let context = NonNull::new(ffi::sws_alloc_context())?;
            (*context.as_ptr()).flags = ffi::SWS_BILINEAR as _;
            (*context.as_ptr()).threads = 0;
            context
        };
        Some(Self { context, bright: None, colours: Default::default(), bright_pixels: Vec::new() })
    }

    /// As it's shown: blue, green, red and 255. In the memory it's given, if that's enough.
    fn scale(&mut self, frame: &AVFrame, size: Size, mut pixels: Vec<u8>) -> Option<Vec<u8>> {
        // A reference of our own to the same picture.
        let mut from = frame.clone();
        if from.format == ffi::AV_PIX_FMT_NV12 {
            self.take_colours_apart(&mut from)?;
        }
        if self.bright.as_ref().is_none_or(|bright| !bright.is_for(frame.color_trc)) {
            self.bright = Bright::new(frame.color_trc);
        }
        if self.bright.is_none() {
            self.convert(from, size, ffi::AV_PIX_FMT_BGRA, 4, &mut pixels)?;
            return Some(pixels);
        }
        let mut bright = mem::take(&mut self.bright_pixels);
        self.convert(from, size, ffi::AV_PIX_FMT_RGBA64LE, 8, &mut bright)?;
        pixels.resize(bright.len() / 2, 0);
        self.bright.as_ref()?.fit(&bright, &mut pixels);
        self.bright_pixels = bright;
        Some(pixels)
    }

    /// Graphics cards give the two colours in turn, which the scaler is several times slower with.
    #[allow(unsafe_code)]
    fn take_colours_apart(&mut self, frame: &mut AVFrame) -> Option<()> {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let (width, height) = (width.div_ceil(2), height.div_ceil(2));
        let line = usize::try_from(frame.linesize[1]).ok().filter(|line| *line >= width * 2)?;
        // SAFETY: the colours of a frame of this format are in the second plane: so many lines, `line` apart,
        // each with two for every two pixels.
        let both = unsafe { slice::from_raw_parts(frame.data[1], line * (height - 1) + width * 2) };
        let [blue, red] = &mut self.colours;
        for plane in [&mut *blue, &mut *red] {
            plane.resize(width * height + PADDING, 0);
        }
        let planes = blue.chunks_exact_mut(width).zip(red.chunks_exact_mut(width));
        for (both, (blue, red)) in both.chunks(line).zip(planes) {
            let pairs = both.as_chunks::<2>().0.iter();
            for ((pair, blue), red) in pairs.zip(blue).zip(red) {
                [*blue, *red] = *pair;
            }
        }
        // SAFETY: `frame` is our own, its brightness still where it was; the colours stay here until the
        // next picture, and it's only used for this one.
        unsafe {
            let frame = frame.as_mut_ptr();
            (*frame).format = ffi::AV_PIX_FMT_YUV420P;
            (*frame).data[1] = blue.as_mut_ptr();
            (*frame).data[2] = red.as_mut_ptr();
            (*frame).linesize[1] = width as i32;
            (*frame).linesize[2] = width as i32;
        }
        Some(())
    }

    /// `into` is then the rows from the top, with nothing between them.
    #[allow(unsafe_code)]
    fn convert(
        &mut self,
        mut from: AVFrame,
        size: Size,
        format: ffi::AVPixelFormat,
        pixel: usize,
        into: &mut Vec<u8>,
    ) -> Option<()> {
        // As browsers guess when it isn't said: big ones are made as television is now.
        let colours = match from.colorspace {
            ffi::AVCOL_SPC_UNSPECIFIED if from.height >= 720 => ffi::AVCOL_SPC_BT709,
            ffi::AVCOL_SPC_UNSPECIFIED => ffi::AVCOL_SPC_SMPTE170M,
            said => said,
        };
        let (row, rows) = (size.width as usize * pixel, size.height as usize);
        let line = row.next_multiple_of(PADDING);
        into.resize(line * rows + PADDING, 0);
        let mut to = AVFrame::new();
        // SAFETY: both frames are ours. The scaler reads one, and writes the other's `rows` lines, `line`
        // apart: that's what `into` has room for, and some more, as it works on several pixels at once.
        unsafe {
            (*from.as_mut_ptr()).colorspace = colours;
            let to = to.as_mut_ptr();
            (*to).width = size.width as i32;
            (*to).height = size.height as i32;
            (*to).format = format;
            (*to).data[0] = into.as_mut_ptr();
            (*to).linesize[0] = line as i32;
            (*to).colorspace = ffi::AVCOL_SPC_RGB;
            (*to).color_range = ffi::AVCOL_RANGE_JPEG;
            // Shown as they are: `Bright` does those that can't be.
            (*to).color_primaries = from.color_primaries;
            (*to).color_trc = from.color_trc;
            if ffi::sws_scale_frame(self.context.as_ptr(), to, from.as_ptr()) < 0 {
                return None;
            }
        }
        if line != row {
            for at in 1..rows {
                into.copy_within(at * line..at * line + row, at * row);
            }
        }
        into.truncate(row * rows);
        Some(())
    }
}

impl Drop for Scaler {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        let mut context = self.context.as_ptr();
        // SAFETY: it's ours, and gone after this.
        unsafe { ffi::sws_free_context(&raw mut context) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns() {
        // 1 2 3
        // 4 5 6
        let pixels: Vec<u8> = (1..=6).flat_map(|n| [n; 4]).collect();
        let size = Size { width: 3, height: 2 };
        let turned = |swap, flip_x, flip_y| -> Vec<u8> {
            let new = turned(pixels.clone(), size, Turn { swap, flip_x, flip_y });
            new.as_chunks::<4>().0.iter().map(|pixel| pixel[0]).collect()
        };
        assert_eq!(turned(false, false, false), [1, 2, 3, 4, 5, 6]);
        assert_eq!(turned(false, true, true), [6, 5, 4, 3, 2, 1]);
        // A quarter to the right: 4 1, 5 2, 6 3. And to the left: 3 6, 2 5, 1 4.
        assert_eq!(turned(true, true, false), [4, 1, 5, 2, 6, 3]);
        assert_eq!(turned(true, false, true), [3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn sizes() {
        let square = ffi::AVRational { num: 0, den: 1 };
        let wide = ffi::AVRational { num: 4, den: 3 };
        let size = |width, height| Some(Size { width, height });
        assert_eq!(shown(640, 480, square, Turn::default()), size(640, 480));
        assert_eq!(shown(1440, 1080, wide, Turn::default()), size(1920, 1080));
        assert_eq!(
            shown(1920, 1080, square, Turn { swap: true, ..Default::default() }),
            size(1080, 1920)
        );
        assert_eq!(shown(0, 480, square, Turn::default()), None);
        assert_eq!(shown(i32::MAX, 480, wide, Turn::default()), None);
    }
}
