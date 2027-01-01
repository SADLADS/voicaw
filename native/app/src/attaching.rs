//! What's found out about a file before it's sent (`utils/mediaDimensions.js`, `services/pdf/pdfPreview.js`): how large it
//! is, so that there's room for it before it comes, and a smaller picture, so that nobody has to download it to see what
//! it is. The file itself is sent as it is. All of it takes a while, so not on the window's thread.

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use image::codecs::webp::WebPEncoder;
use image::imageops::{FilterType, resize};
use image::metadata::Orientation;
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageError, ImageFormat,
    ImageReader, Rgb, RgbImage, RgbaImage,
};
use jpeg_encoder::{ChromaSubsamplingMethod, ColorType, SamplingFactor};
use voicaw_client::attachment::{Known, Source, is_book, is_pdf, is_sound};
use voicaw_client::book::Book;
use voicaw_pdf::{Document, Part};
use voicaw_video::{Size, Video};

use crate::pictures::decode;
use crate::video::decoder;

/// Larger pictures and PDFs are only files.
const MOST_READ: u64 = 50 * 1024 * 1024;
/// Twice what a chat shows, for sharp screens.
const PICTURE: (f32, f32) = (840., 720.);
/// The longest side of a video's still.
const STILL: u32 = 720;
/// Of a PDF, and of a book.
const PAGE: (f32, f32) = (280., 400.);
/// Of the file's size: a smaller picture that isn't smaller than this isn't worth another download.
const WORTH: f32 = 0.75;
const QUALITY: u8 = 85;
const STILL_QUALITY: u8 = 80;
/// A profile of colours is hardly ever larger.
const MOST_PROFILE: usize = 64 * 1024;

/// `kind`: its type.
pub fn look(file: &Source, kind: &str, name: &str) -> Known {
    let found = if is_book(kind, name) {
        file.open().ok().and_then(|file| book(Book::open(file).ok()?.cover()?))
    } else if is_pdf(kind, name) {
        read(file).and_then(|file| pdf(&file))
    } else if kind.starts_with("image/") {
        read(file).and_then(|file| picture(&file))
    } else if kind.starts_with("video/") {
        video(file)
    } else if is_sound(kind, name) {
        sound(file)
    } else {
        None
    };
    found.unwrap_or_default()
}

fn read(file: &Source) -> Option<Vec<u8>> {
    if file.size() > MOST_READ {
        return None;
    }
    let mut all = Vec::with_capacity(file.size() as usize);
    file.open().ok()?.read_to_end(&mut all).ok()?;
    Some(all)
}

fn picture(file: &[u8]) -> Option<Known> {
    let only = |shape| Some(Known { shape: Some(shape), ..Known::default() });
    if decode::is_avif(file) {
        let mut avif = decode::avif(file)?;
        avif.fit(Size { width: 1, height: 1 }).ok()?;
        let natural = avif.frame().ok()??.natural;
        return only((natural.width, natural.height));
    }
    let format = image::guess_format(file).ok()?;
    let moves = decode::moves(file, format)?;
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    reader.limits(decode::limits());
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder.icc_profile().ok().flatten();
    let (width, height) = decoder.dimensions();
    let lies = matches!(
        turned,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let shape = if lies { (height, width) } else { (width, height) };
    let mut image = match DynamicImage::from_decoder(decoder) {
        Ok(image) => image,
        // It's right, but would take too much memory here.
        Err(ImageError::Limits(_)) => return only(shape),
        Err(_) => return None,
    };
    // A GIF is shown as it is even if it doesn't move, as today.
    if moves || format == ImageFormat::Gif {
        return only(shape);
    }
    let scale = (PICTURE.0 / shape.0 as f32).min(PICTURE.1 / shape.1 as f32);
    if scale >= 1. {
        return only(shape);
    }
    image.apply_orientation(turned);
    let small = smaller(image, scaled(shape, scale), format, profile)
        .filter(|small| (small.len() as f32) < file.len() as f32 * WORTH);
    Some(Known { shape: Some(shape), small: small.map(Arc::from), ..Known::default() })
}

/// Drawn anew on white, like a page: nothing of the book's own file goes along.
fn book(cover: Vec<u8>) -> Option<Known> {
    // What a browser can't run, whatever the book says it is.
    use ImageFormat::{Gif, Jpeg, Png, WebP};
    image::guess_format(&cover).ok().filter(|it| [Gif, Jpeg, Png, WebP].contains(it))?;
    let cover = decode::still(&cover)?;
    let size = cover.dimensions();
    let on_white = RgbImage::from_fn(size.0, size.1, |x, y| {
        let [shades @ .., seen] = cover.get_pixel(x, y).0;
        let seen = u32::from(seen);
        Rgb(shades.map(|shade| ((u32::from(shade) * seen + 255 * (255 - seen) + 127) / 255) as u8))
    });
    let scale = (PAGE.0 / size.0 as f32).min(PAGE.1 / size.1 as f32).min(1.);
    let size = scaled(size, scale);
    let small = resize(&on_white, size.0, size.1, FilterType::CatmullRom);
    let small = jpeg(&small, QUALITY, None)?;
    Some(Known { shape: Some(size), small: Some(small.into()), ..Known::default() })
}

fn scaled(shape: (u32, u32), scale: f32) -> (u32, u32) {
    let side = |side: u32| ((side as f32 * scale).round() as u32).max(1);
    (side(shape.0), side(shape.1))
}

/// Drawn anew, so nothing else that's in the file comes along: not where it was taken, or with what.
fn smaller(
    image: DynamicImage,
    size: (u32, u32),
    format: ImageFormat,
    profile: Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    // Its numbers mean other colours without it. (Not one for ink: those are light's by now.)
    let profile = profile
        .filter(|it| it.len() <= MOST_PROFILE && it.get(16..20).is_some_and(|it| it == b"RGB "));
    if image.color().has_alpha() && format != ImageFormat::Bmp {
        let small = smaller_with_holes(image.into_rgba8(), size);
        if small.pixels().any(|pixel| pixel.0[3] < 255) {
            let Some(profile) = profile else {
                let encoder = webp::Encoder::from_rgba(&small, size.0, size.1);
                return Some(encoder.encode_simple(false, QUALITY.into()).ok()?.to_vec());
            };
            // Only this one can write a profile. It's larger.
            let mut file = Vec::new();
            let mut encoder = WebPEncoder::new_lossless(&mut file);
            encoder.set_icc_profile(profile).ok()?;
            encoder.write_image(&small, size.0, size.1, ExtendedColorType::Rgba8).ok()?;
            return Some(file);
        }
        return jpeg(&DynamicImage::from(small).into_rgb8(), QUALITY, profile);
    }
    let small = resize(&image.into_rgb8(), size.0, size.1, FilterType::CatmullRom);
    jpeg(&small, QUALITY, profile)
}

/// What isn't seen has no colour to give to what's beside it.
pub(crate) fn smaller_with_holes(mut image: RgbaImage, size: (u32, u32)) -> RgbaImage {
    let each = |image: &mut RgbaImage, change: fn(u32, u32) -> u32| {
        for pixel in image.pixels_mut().filter(|pixel| pixel.0[3] < 255) {
            let [shades @ .., seen] = &mut pixel.0;
            for shade in shades {
                *shade = change((*shade).into(), (*seen).into()).min(255) as u8;
            }
        }
    };
    each(&mut image, |shade, seen| (shade * seen + 127) / 255);
    let mut small = resize(&image, size.0, size.1, FilterType::CatmullRom);
    each(&mut small, |shade, seen| (shade * 255 + seen / 2).checked_div(seen).unwrap_or(0));
    small
}

fn jpeg(image: &RgbImage, quality: u8, profile: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut file = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut file, quality);
    // As browsers do: colours are kept at half the size, which nobody sees and saves much.
    encoder.set_sampling_factor(SamplingFactor::F_2_2);
    encoder.set_chroma_subsampling_method(ChromaSubsamplingMethod::Average);
    encoder.set_optimized_huffman_tables(true);
    if let Some(profile) = profile {
        encoder.add_icc_profile(&profile).ok()?;
    }
    let (width, height) = (image.width().try_into().ok()?, image.height().try_into().ok()?);
    encoder.encode(image, width, height, ColorType::Rgb).ok()?;
    Some(file)
}

/// Of pixels as the screen has them: blue, green, red and one more.
fn jpeg_of(pixels: &[u8], width: u32, height: u32, quality: u8) -> Option<Vec<u8>> {
    let shades =
        pixels.as_chunks::<4>().0.iter().flat_map(|[blue, green, red, _]| [*red, *green, *blue]);
    jpeg(&RgbImage::from_raw(width, height, shades.collect())?, quality, None)
}

fn video(file: &Source) -> Option<Known> {
    let mut video = Video::open(&decoder().ok()?, file.open().ok()?, false).ok()?;
    let about = *video.about();
    let shape = about.picture?;
    let mut still = || {
        video.fit(Size { width: STILL, height: STILL }).ok()?;
        let still = video.picture(Duration::ZERO).ok()??;
        jpeg_of(&still.pixels, still.size.width, still.size.height, STILL_QUALITY)
    };
    Some(Known {
        small: still().map(Arc::from),
        shape: Some((shape.width, shape.height)),
        length: about.length.map(|length| length.as_secs_f64()).filter(|length| *length > 0.),
        ..Known::default()
    })
}

/// How long it is.
fn sound(file: &Source) -> Option<Known> {
    let sound = Video::open(&decoder().ok()?, file.open().ok()?, false).ok()?;
    let length = sound.about().length.map(|length| length.as_secs_f64());
    Some(Known { length: length.filter(|length| *length > 0.), ..Known::default() })
}

/// Nothing at all of one that needs a password.
fn pdf(file: &[u8]) -> Option<Known> {
    let mut pdf = Document::open(file, "").ok()?;
    let pages = u32::try_from(pdf.pages().len()).ok();
    let page = pdf.pages()[0];
    let scale = (PAGE.0 / page.width).min(PAGE.1 / page.height);
    let side = |side: f32| (side * scale).round().max(1.) as u16;
    let (width, height) = (side(page.width), side(page.height));
    let mut first = || {
        if !scale.is_finite() || scale <= 0. {
            return None;
        }
        let pixels = pdf.draw(Part { page: 0, scale, left: 0, top: 0, width, height }).ok()?;
        jpeg_of(&pixels, width.into(), height.into(), QUALITY)
    };
    let small = first().map(Arc::from);
    let shape = small.is_some().then_some((width.into(), height.into()));
    Some(Known { shape, pages, small, ..Known::default() })
}

#[cfg(test)]
mod tests {
    use image::codecs::gif::GifEncoder;
    use image::{Frame, Rgba};

    use super::*;

    /// Not one colour: a file of that is smaller than any picture of it.
    fn busy(width: u32, height: u32, seen: u8) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            let noise = (x * 7919 + y * 104_729 + x * y) as u8;
            Rgba([noise, (x / 8) as u8, (y / 8) as u8, if x < width / 2 { seen } else { 255 }])
        })
    }

    fn file(image: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        image.into().write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    fn of(file: Vec<u8>, kind: &str) -> Known {
        look(&Source::memory(file), kind, "it")
    }

    fn small(known: &Known) -> (ImageFormat, RgbaImage) {
        let small = known.small.as_deref().unwrap();
        (image::guess_format(small).unwrap(), image::load_from_memory(small).unwrap().into_rgba8())
    }

    #[test]
    fn a_big_picture_gets_a_smaller_one() {
        let known = of(file(busy(1680, 1000, 255), ImageFormat::Png), "image/png");
        assert_eq!(known.shape, Some((1680, 1000)));
        let (format, it) = small(&known);
        assert_eq!((format, it.dimensions()), (ImageFormat::Jpeg, (840, 500)));

        let known = of(file(busy(1000, 1440, 0), ImageFormat::Png), "image/png");
        let (format, it) = small(&known);
        assert_eq!((format, it.dimensions()), (ImageFormat::WebP, (500, 720)));
        assert_eq!((it.get_pixel(10, 10).0[3], it.get_pixel(490, 10).0[3]), (0, 255));
    }

    #[test]
    fn what_is_small_moves_or_would_not_save_much_stays_as_it_is() {
        let known = of(file(busy(840, 720, 255), ImageFormat::Png), "image/png");
        assert_eq!(known, Known { shape: Some((840, 720)), ..Known::default() });
        let mut gif = Vec::new();
        GifEncoder::new(&mut gif).encode_frame(Frame::new(busy(900, 900, 255))).unwrap();
        assert_eq!(of(gif, "image/gif"), Known { shape: Some((900, 900)), ..Known::default() });
        let plain = RgbaImage::from_pixel(2000, 2000, Rgba([1, 2, 3, 255]));
        let known = of(file(plain, ImageFormat::WebP), "image/webp");
        assert_eq!(known, Known { shape: Some((2000, 2000)), ..Known::default() });
    }

    #[test]
    fn it_is_the_right_way_up_and_says_nothing_else() {
        let picture =
            file(DynamicImage::from(busy(2000, 1000, 255)).into_rgb8(), ImageFormat::Jpeg);
        // As a phone held upright writes it: lying, "turn me" (6) and where it was.
        let mut about = b"Exif\0\0II*\0\x08\0\0\0\x02\0".to_vec();
        about.extend(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0");
        about.extend(b"\x0f\x01\x02\0\x07\0\0\0\x26\0\0\0\0\0\0\0SECRET\0");
        let length = (about.len() as u16 + 2).to_be_bytes();
        let turned = [&picture[..2], b"\xff\xe1", &length, &about, &picture[2..]].concat();
        let known = of(turned, "image/jpeg");
        assert_eq!(known.shape, Some((1000, 2000)));
        assert_eq!(small(&known).1.dimensions(), (360, 720));
        assert!(!known.small.unwrap().windows(6).any(|bytes| bytes == b"SECRET"));
    }

    #[test]
    fn nothing_is_known_of_what_cannot_be_read() {
        let mut broken = file(busy(1000, 1000, 255), ImageFormat::Png);
        broken.truncate(5000);
        for (file, kind) in [
            (broken, "image/png"),
            (b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(), "image/svg+xml"),
            (Vec::new(), "image/png"),
            (file(busy(10, 10, 255), ImageFormat::Png), "text/plain"),
        ] {
            assert_eq!(of(file, kind), Known::default());
        }
    }
}
