//! A picture's file as what's drawn: no larger than it's shown, and one that moves a frame at a time, so that none holds
//! more than a few.

use std::io::{BufRead, Cursor, Seek};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::channel::mpsc::{Receiver, channel};
use futures::executor::block_on;
use futures::{SinkExt, StreamExt};
use gpui::{AsyncApp, RenderImage};
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::imageops::{FilterType, blur, crop_imm, replace, resize};
use image::metadata::{LoopCount, Orientation};
use image::{
    AnimationDecoder, Delay, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Limits,
    RgbaImage,
};

use voicaw_video::{Drawing, Size};

use crate::ui;
use crate::video::{self, Shared};

/// What one may take while it's read: anybody can have sent it.
const MOST_ACROSS: u32 = 16_384;
const MOST_BYTES: u64 = 320 * 1024 * 1024;
/// Those that say they're faster than this mean nothing by it: browsers show them at `USUAL`.
const FASTEST: Duration = Duration::from_millis(10);
const USUAL: Duration = Duration::from_millis(100);

/// Width and height.
pub type Extent = (u32, u32);

pub struct Drawn {
    pub image: Arc<RenderImage>,
    /// How big its file says it is.
    pub natural: Extent,
}

pub enum Opened {
    Still(Drawn),
    /// To be played.
    Moves,
}

/// As large as fits into `room` without being larger than it is.
pub fn fit(natural: Extent, room: (f32, f32)) -> (f32, f32) {
    let (width, height) = (natural.0 as f32, natural.1 as f32);
    let scale = (room.0 / width).min(room.1 / height).min(1.);
    (width * scale, height * scale)
}

pub fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MOST_ACROSS);
    limits.max_image_height = Some(MOST_ACROSS);
    limits.max_alloc = Some(MOST_BYTES);
    limits
}

/// For the screen. `slack`: how much larger than `room` it may stay, for the graphics card to make smaller.
fn drawn(image: RgbaImage, room: Extent, slack: f32) -> Option<Drawn> {
    drawn_of(image.dimensions(), image, room, slack)
}

/// `natural`: before it was made smaller.
fn drawn_of(natural: Extent, image: RgbaImage, room: Extent, slack: f32) -> Option<Drawn> {
    let (width, height) = fit(natural, (room.0 as f32, room.1 as f32));
    let (width, height) = (width.round().max(1.) as u32, height.round().max(1.) as u32);
    let is_near = image.width() as f32 <= width as f32 * slack;
    let image = if is_near { image } else { resize(&image, width, height, FilterType::Triangle) };
    let image = ui::turned(image);
    let (width, height) = image.dimensions();
    Some(Drawn { image: ui::image(image.into_raw(), width, height)?, natural })
}

/// Takes a while. None if it's no picture, or one that nobody could want. `room`: in the screen's pixels.
pub fn open(file: &[u8], room: Extent) -> Option<Opened> {
    if is_avif(file) {
        let mut avif = avif(file)?;
        if avif.frames() > 1 {
            return Some(Opened::Moves);
        }
        avif.fit(Size { width: room.0, height: room.1 }).ok()?;
        let (natural, image, _) = image_of(avif.frame().ok()??)?;
        return drawn_of(natural, image, room, 1.).map(Opened::Still);
    }
    let format = image::guess_format(file).ok()?;
    if moves(file, format)? {
        return Some(Opened::Moves);
    }
    drawn(still(file)?, room, 1.).map(Opened::Still)
}

/// One that's looked at from near.
pub enum Whole {
    /// As large as it is, then half that and so on: nothing's drawn much smaller than it is.
    Still(Vec<Drawn>),
    /// To be played.
    Moves,
}

/// Takes a while. None if it's no picture.
pub fn whole(file: &[u8]) -> Option<Whole> {
    /// What every graphics card takes.
    const MOST: u32 = 8192;
    /// Drawn smaller than half of this it's hardly a picture.
    const LEAST: u32 = 512;
    let moves = match is_avif(file) {
        true => avif(file)?.frames() > 1,
        false => moves(file, image::guess_format(file).ok()?)?,
    };
    if moves {
        return Some(Whole::Moves);
    }
    let mut image = still(file)?;
    let natural = image.dimensions();
    let (width, height) = fit(natural, (MOST as f32, MOST as f32));
    let size = (width.round().max(1.) as u32, height.round().max(1.) as u32);
    if size != natural {
        image = resize(&image, size.0, size.1, FilterType::Triangle);
    }
    image = ui::turned(image);
    let mut all = Vec::new();
    loop {
        let (width, height) = image.dimensions();
        let next = (width.max(height) / 2 >= LEAST).then(|| half(&image));
        all.push(Drawn { image: ui::image(image.into_raw(), width, height)?, natural });
        match next {
            Some(next) => image = next,
            None => return Some(Whole::Still(all)),
        }
    }
}

/// Half as large, each pixel of four. Much quicker than resizing to any size.
fn half(image: &RgbaImage) -> RgbaImage {
    let (width, height) = image.dimensions();
    let (wide, high) = ((width / 2).max(1), (height / 2).max(1));
    let row = width as usize * 4;
    // One that's only a pixel wide or high has no other beside it.
    let (beside, under) = (if width > 1 { 4 } else { 0 }, if height > 1 { row } else { 0 });
    let from = image.as_raw();
    let mut pixels = Vec::with_capacity(wide as usize * high as usize * 4);
    for y in 0..high as usize {
        let rows = &from[2 * y * row..];
        for x in 0..wide as usize {
            let four = &rows[8 * x..];
            for at in 0..4 {
                let sum = [at, at + beside, at + under, at + under + beside];
                pixels.push((sum.map(|at| u16::from(four[at])).iter().sum::<u16>() / 4) as u8);
            }
        }
    }
    RgbaImage::from_raw(wide, high, pixels).expect("it's as many")
}

/// One that's drawn small, with all its frames if it moves: they're kept for as long as it is.
pub fn small(file: &[u8], room: Extent) -> Option<Arc<RenderImage>> {
    /// Nobody needs more of one that small.
    const MOST: usize = 200;
    if let Opened::Still(it) = open(file, room)? {
        return Some(it.image);
    }
    let mut all = Vec::new();
    let mut take = |image: RgbaImage, lasts| {
        let (width, height) = fit(image.dimensions(), (room.0 as f32, room.1 as f32));
        let size = (width.round().max(1.) as u32, height.round().max(1.) as u32);
        let image = if image.dimensions() == size {
            image
        } else {
            resize(&image, size.0, size.1, FilterType::Triangle)
        };
        let delay = Delay::from_saturating_duration(stays(lasts));
        all.push(Frame::from_parts(ui::turned(image), 0, 0, delay));
    };
    if is_avif(file) {
        let mut avif = avif(file)?;
        avif.fit(Size { width: room.0, height: room.1 }).ok()?;
        for _ in 0..MOST {
            let Some(frame) = avif.frame().ok()? else { break };
            let (_, image, lasts) = image_of(frame)?;
            take(image, lasts);
        }
    } else {
        let (frames, _) = frames(Cursor::new(file), image::guess_format(file).ok()?)?;
        for frame in frames.take(MOST).map_while(Result::ok) {
            let lasts = frame.delay().into();
            take(frame.into_buffer(), lasts);
        }
    }
    (!all.is_empty()).then(|| Arc::new(RenderImage::new(all)))
}

/// Only `voicaw-decoder` reads those.
pub fn is_avif(file: &[u8]) -> bool {
    let Some((head, rest)) = file.split_first_chunk::<8>() else { return false };
    let [a, b, c, d, kind @ ..] = *head;
    let kinds = (u32::from_be_bytes([a, b, c, d]) as usize).saturating_sub(8).min(rest.len());
    // (What's between isn't one that's looked for.)
    kind == *b"ftyp"
        && rest[..kinds].as_chunks().0.iter().any(|kind| [*b"avif", *b"avis"].contains(kind))
}

pub fn avif<File: AsRef<[u8]>>(file: File) -> Option<Drawing<Cursor<File>>> {
    Drawing::open(&video::decoder().ok()?, Cursor::new(file)).ok()
}

/// How large it is, a frame of it, maybe smaller, and how long that's shown.
fn image_of(frame: voicaw_video::Frame) -> Option<(Extent, RgbaImage, Duration)> {
    let image = RgbaImage::from_raw(frame.size.width, frame.size.height, frame.pixels)?;
    Some(((frame.natural.width, frame.natural.height), image, frame.lasts))
}

/// How large it is once it's the way up it's meant to be, by what its file says first.
pub fn extent(file: &[u8]) -> Option<Extent> {
    let mut reader = ImageReader::with_format(Cursor::new(file), image::guess_format(file).ok()?);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let is_on_its_side = matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH)
    );
    Some(if is_on_its_side { (height, width) } else { (width, height) })
        .filter(|(width, height)| *width > 0 && *height > 0)
}

/// All of one, the way up it's meant to be. The first of those that move.
pub fn still(file: &[u8]) -> Option<RgbaImage> {
    if is_avif(file) {
        return Some(image_of(avif(file)?.frame().ok()??)?.1);
    }
    let format = image::guess_format(file).ok()?;
    moves(file, format)?;
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(turned);
    Some(image.into_rgba8())
}

fn each(image: &mut RgbaImage, change: fn(u16, u16) -> u16) {
    for pixel in image.pixels_mut() {
        let [red, green, blue, seen] = pixel.0;
        let with = |shade: u8| change(shade.into(), seen.into()).min(255) as u8;
        pixel.0 = [with(red), with(green), with(blue), seen];
    }
}

/// One in the tray that's a spoiler (`.attachment-draft.spoiler`): it's still told what it is. `density`: how many of the
/// screen's pixels one of ours has.
pub fn veiled(file: &[u8], density: f32) -> Option<Drawn> {
    /// `filter: blur(8px)`.
    const BLUR: f32 = 8.;
    let image = still(file)?;
    let natural = image.dimensions();
    let side = (super::TILE * density).round().max(1.) as u32;
    // Its middle, as large as fills it.
    let part = natural.0.min(natural.1);
    let (left, top) = ((natural.0 - part) / 2, (natural.1 - part) / 2);
    let middle = crop_imm(&image, left, top, part, part).to_image();
    let mut middle = resize(&middle, side, side, FilterType::Triangle);
    each(&mut middle, |shade, seen| shade * seen / 255);
    // It fades at its edges.
    let around = (BLUR * density * 3.).ceil() as u32;
    let mut wide = RgbaImage::new(side + around * 2, side + around * 2);
    replace(&mut wide, &middle, around.into(), around.into());
    let wide = blur(&wide, BLUR * density);
    let mut seen = crop_imm(&wide, around, around, side, side).to_image();
    each(&mut seen, |shade, seen| (shade * 255).checked_div(seen).unwrap_or(0));
    Some(Drawn { natural, ..drawn(seen, (side, side), 1.)? })
}

/// What's seen of one through a cover (`.attachment-spoiler-content`): hardly more than its colours. `size`: how large
/// it's drawn. It's worked out small, as nobody sees the difference.
pub fn covered(file: &[u8], size: impl Fn(Extent) -> (f32, f32)) -> Option<Drawn> {
    /// `filter: blur(44px)`, then `transform: scale(1.2)`.
    const BLUR: f32 = 44.;
    const LARGER: f32 = 1.2;
    const SMALLER: f32 = 8.;
    let image = still(file)?;
    let natural = image.dimensions();
    let size = size(natural);
    let (width, height) =
        ((size.0 / SMALLER).round().max(1.) as u32, (size.1 / SMALLER).round().max(1.) as u32);
    let mut image = resize(&image, width, height, FilterType::Triangle);
    // What isn't seen has no colour to give to what's beside it.
    each(&mut image, |shade, seen| shade * seen / 255);
    let around = (BLUR / SMALLER * 3.).ceil() as u32;
    let mut wide = RgbaImage::new(width + around * 2, height + around * 2);
    replace(&mut wide, &image, around.into(), around.into());
    let wide = blur(&wide, BLUR / SMALLER);
    let part = |side: u32| ((side as f32 / LARGER).round() as u32).max(1);
    let (left, top) = ((width - part(width)) / 2, (height - part(height)) / 2);
    let seen = crop_imm(&wide, around + left, around + top, part(width), part(height));
    let mut seen = seen.to_image();
    each(&mut seen, |shade, seen| (shade * 255).checked_div(seen).unwrap_or(0));
    // Larger again here: the graphics card would let its edges fade.
    let whole = (size.0.round().max(1.) as u32, size.1.round().max(1.) as u32);
    let seen = resize(&seen, whole.0, whole.1, FilterType::Triangle);
    Some(Drawn { natural, ..drawn(seen, whole, 1.)? })
}

/// None if it can't be read, or is of a kind that isn't shown.
pub fn moves(file: &[u8], format: ImageFormat) -> Option<bool> {
    let file = Cursor::new(file);
    match format {
        ImageFormat::Gif => {
            Some(frames(file, format)?.0.take(2).filter(Result::is_ok).count() == 2)
        }
        ImageFormat::WebP => Some(WebPDecoder::new(file).ok()?.has_animation()),
        ImageFormat::Png => PngDecoder::with_limits(file, limits()).ok()?.is_apng().ok(),
        ImageFormat::Jpeg | ImageFormat::Bmp => Some(false),
        _ => None,
    }
}

type Frames<'a> = (image::Frames<'a>, LoopCount);

/// All of one that moves, once.
fn frames<'a>(file: impl BufRead + Seek + 'a, format: ImageFormat) -> Option<Frames<'a>> {
    match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(file).ok()?;
            decoder.set_limits(limits()).ok()?;
            let times = decoder.loop_count();
            Some((decoder.into_frames(), times))
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(file).ok()?;
            decoder.set_limits(limits()).ok()?;
            let times = decoder.loop_count();
            Some((decoder.into_frames(), times))
        }
        ImageFormat::Png => {
            let decoder = PngDecoder::with_limits(file, limits()).ok()?.apng().ok()?;
            let times = decoder.loop_count();
            Some((decoder.into_frames(), times))
        }
        _ => None,
    }
}

fn stays(lasts: Duration) -> Duration {
    if lasts <= FASTEST { USUAL } else { lasts }
}

/// Its frames, each with how long it stays, made on a thread of its own one ahead of what's shown. It ends when nobody
/// takes them any more.
pub fn play(file: Arc<Vec<u8>>, room: Extent) -> Receiver<(Drawn, Duration)> {
    // As large as is made without a second look: a frame is seen for a moment only.
    const SLACK: f32 = 1.5;
    let (mut to, from) = channel(0);
    let show = move |natural, image, lasts| {
        let frame = drawn_of(natural, image, room, SLACK)?;
        block_on(to.send((frame, stays(lasts)))).ok()
    };
    let play = move || {
        if is_avif(&file) { play_avif(file, room, show) } else { play_other(&file, show) }
    };
    // Without one it doesn't move.
    let _ = std::thread::Builder::new().name("picture".into()).spawn(play);
    from
}

/// Until `show` has nobody to show it to.
fn play_avif(
    file: Arc<Vec<u8>>,
    room: Extent,
    mut show: impl FnMut(Extent, RgbaImage, Duration) -> Option<()>,
) -> Option<()> {
    let mut avif = avif(Shared(file))?;
    avif.fit(Size { width: room.0, height: room.1 }).ok()?;
    let mut round = 0;
    while avif.times().is_none_or(|times| round < times) {
        while let Some(frame) = avif.frame().ok()? {
            let (natural, image, lasts) = image_of(frame)?;
            show(natural, image, lasts)?;
        }
        round = round.saturating_add(1);
    }
    Some(())
}

fn play_other(
    file: &[u8],
    mut show: impl FnMut(Extent, RgbaImage, Duration) -> Option<()>,
) -> Option<()> {
    let format = image::guess_format(file).ok()?;
    let mut round = 0;
    loop {
        let (frames, times) = frames(Cursor::new(file), format)?;
        let mut is_any = false;
        for frame in frames {
            let Ok(frame) = frame else { break };
            let lasts = frame.delay().into();
            let image = frame.into_buffer();
            show(image.dimensions(), image, lasts)?;
            is_any = true;
        }
        round += 1;
        let is_over = matches!(times, LoopCount::Finite(times) if round >= times.get());
        if is_over || !is_any {
            return Some(());
        }
    }
}

/// Shows them when they're due, until they end or `show` says that it isn't wanted any more.
pub async fn follow(
    mut frames: impl StreamExt<Item = (Drawn, Duration)> + Unpin,
    mut show: impl FnMut(Drawn, &mut AsyncApp) -> bool,
    cx: &mut AsyncApp,
) {
    let mut due = Instant::now();
    while let Some((drawn, lasts)) = frames.next().await {
        let wait = due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            cx.background_executor().timer(wait).await;
        }
        // Not hurried after it was held up.
        due = Instant::now().max(due) + lasts;
        if !show(drawn, cx) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use image::Rgba;
    use image::codecs::gif::{GifEncoder, Repeat};

    use super::*;

    fn one(width: u32, height: u32, shade: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba(shade))
    }

    fn file(image: &RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        image.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    fn gif(shades: &[[u8; 4]], delay: u32, repeat: Repeat) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = GifEncoder::new(&mut file);
        encoder.set_repeat(repeat).unwrap();
        for shade in shades {
            let delay = Delay::from_numer_denom_ms(delay, 1);
            encoder.encode_frame(Frame::from_parts(one(40, 20, *shade), 0, 0, delay)).unwrap();
        }
        drop(encoder);
        file
    }

    #[test]
    fn one_is_made_as_large_as_it_is_shown() {
        let red = file(&one(400, 200, [255, 0, 0, 255]), ImageFormat::Png);
        let Some(Opened::Still(it)) = open(&red, (100, 100)) else { panic!("a still one") };
        assert_eq!(it.natural, (400, 200));
        assert_eq!((it.image.size(0).width.0, it.image.size(0).height.0), (100, 50));
        assert_eq!(it.image.as_bytes(0).unwrap()[..4], [0, 0, 255, 255]);
        let Some(Opened::Still(it)) = open(&red, (4000, 4000)) else { panic!("a still one") };
        assert_eq!(it.image.size(0).width.0, 400);
    }

    #[test]
    fn one_to_look_at_from_near_is_there_in_every_size() {
        let wide = file(&one(9000, 90, [255, 0, 0, 255]), ImageFormat::Png);
        let Some(Whole::Still(all)) = whole(&wide) else { panic!("a still one") };
        let sizes: Vec<_> = all.iter().map(|it| it.image.size(0).width.0).collect();
        assert_eq!(sizes, [8192, 4096, 2048, 1024, 512]);
        assert!(all.iter().all(|it| it.natural == (9000, 90)));
        let small = file(&one(40, 20, [255, 0, 0, 255]), ImageFormat::Png);
        assert!(matches!(whole(&small), Some(Whole::Still(all)) if all.len() == 1));
        let twice = gif(&[[255, 0, 0, 255], [0, 0, 255, 255]], 50, Repeat::Infinite);
        assert!(matches!(whole(&twice), Some(Whole::Moves)));
        assert!(whole(b"<html>").is_none());
    }

    #[test]
    fn half_of_one_is_each_four_together() {
        let four = [[0, 0, 0, 255], [100, 0, 0, 255], [0, 40, 0, 255], [100, 0, 8, 255]];
        let image = RgbaImage::from_raw(2, 2, four.concat()).unwrap();
        assert_eq!(half(&image).into_raw(), [50, 10, 2, 255]);
        // What's left over at the end goes, and one that's a line stays one.
        assert_eq!(half(&one(5, 3, [9, 9, 9, 255])).dimensions(), (2, 1));
        assert_eq!(half(&one(1, 6, [9, 9, 9, 255])), one(1, 3, [9, 9, 9, 255]));
    }

    #[test]
    fn what_is_no_picture_is_none() {
        let mut broken = file(&one(40, 20, [1, 2, 3, 255]), ImageFormat::Png);
        broken.truncate(50);
        for file in
            [b"<html>".as_slice(), b"", b"<svg xmlns='http://www.w3.org/2000/svg'/>", &broken]
        {
            assert!(open(file, (100, 100)).is_none());
        }
        // It says it's enormous.
        let mut huge = file(&one(1, 1, [1, 2, 3, 255]), ImageFormat::Bmp);
        huge[18..22].copy_from_slice(&1_000_000_i32.to_le_bytes());
        huge[22..26].copy_from_slice(&1_000_000_i32.to_le_bytes());
        assert!(open(&huge, (100, 100)).is_none());
    }

    #[test]
    fn a_small_one_has_all_its_frames() {
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        let moving = small(&gif(&[red, blue, red], 50, Repeat::Infinite), (10, 10)).unwrap();
        assert_eq!((moving.frame_count(), moving.size(1).width.0), (3, 10));
        assert_eq!(moving.as_bytes(1).unwrap()[..4], [255, 0, 0, 255]);
        let still = small(&file(&one(40, 20, red), ImageFormat::Png), (10, 10)).unwrap();
        assert_eq!((still.frame_count(), still.size(0).height.0), (1, 5));
        assert!(small(b"<html>", (10, 10)).is_none());
    }

    #[test]
    fn one_that_moves_is_played_as_often_as_it_says() {
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        assert!(matches!(
            open(&gif(&[red], 50, Repeat::Infinite), (100, 100)),
            Some(Opened::Still(_))
        ));
        let twice = gif(&[red, blue], 50, Repeat::Finite(2));
        assert!(matches!(open(&twice, (100, 100)), Some(Opened::Moves)));
        let shown: Vec<_> = block_on(play(Arc::new(twice), (100, 100)).collect());
        let shades: Vec<_> =
            shown.iter().map(|(it, _)| it.image.as_bytes(0).unwrap()[0] > 128).collect();
        assert_eq!(shades, [false, true, false, true]);
        assert!(shown.iter().all(|(_, lasts)| *lasts == Duration::from_millis(50)));
        // And one without an end for as long as somebody looks.
        let forever = Arc::new(gif(&[red, blue], 0, Repeat::Infinite));
        let some: Vec<_> = block_on(play(forever.clone(), (100, 100)).take(5).collect());
        assert!(some.iter().all(|(_, lasts)| *lasts == USUAL));
        let since = std::time::Instant::now();
        while Arc::strong_count(&forever) > 1 {
            assert!(since.elapsed() < Duration::from_secs(5), "its thread goes on");
            std::thread::yield_now();
        }
    }
}
