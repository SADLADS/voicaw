//! A chapter's pictures: made when they're nearly seen, and forgotten once they're far away.

use std::io::Cursor;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use gpui::{App, AppContext, AsyncApp, Context, RenderImage, Task, WeakEntity};
use image::{ImageFormat, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{ImageHrefResolver, ImageKind, Options, Tree, fontdb};
use voicaw_client::book::{Book, Drawn, Length, Picture, Source};

use super::reader::BookReader;
use crate::pictures::decode::{self, Extent, Opened};
use crate::ui;

/// The book, for whoever needs something of it.
#[derive(Clone)]
pub struct Shared(Arc<Mutex<Book<Cursor<Vec<u8>>>>>);

impl Shared {
    pub fn new(book: Book<Cursor<Vec<u8>>>) -> Self {
        Self(Arc::new(Mutex::new(book)))
    }

    pub fn get(&self) -> MutexGuard<'_, Book<Cursor<Vec<u8>>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How large one is by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Natural {
    Of(f32, f32),
    /// Only its shape's known: it's as wide as there's room.
    Shape(f32, f32),
    /// It can't be shown.
    None,
}

/// Takes a while.
pub fn natural(book: &Shared, source: &Source) -> Natural {
    let drawn = book.get().picture(source);
    match drawn {
        Some(Drawn::Pixels(file)) => decode::extent(&file)
            .map_or(Natural::None, |(width, height)| Natural::Of(width as f32, height as f32)),
        Some(Drawn::Drawing { text, has_width, .. }) => match tree(&text, None) {
            Some(tree) if has_width => Natural::Of(tree.size().width(), tree.size().height()),
            Some(tree) => Natural::Shape(tree.size().width(), tree.size().height()),
            None => Natural::None,
        },
        None => Natural::None,
    }
}

/// `inside`: the book, and where in it the drawing is, for its own pictures.
fn tree(text: &str, inside: Option<(Shared, String)>) -> Option<Tree> {
    static FONTS: LazyLock<Arc<fontdb::Database>> = LazyLock::new(|| {
        let mut fonts = fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    });
    // Only the book's own pictures: never a file of the computer's, or anything on the web.
    let resolver = ImageHrefResolver {
        resolve_data: Box::new(|_, _, _| None),
        resolve_string: Box::new(move |link, _| {
            let (book, from) = inside.as_ref()?;
            let file = book.get().picture_in(from, link)?;
            // Made smaller here if it's too large, which nobody else looks at.
            let image = decode::still(&file)?;
            let mut file = Cursor::new(Vec::new());
            image.write_to(&mut file, ImageFormat::Png).ok()?;
            Some(ImageKind::PNG(Arc::new(file.into_inner())))
        }),
    };
    let options =
        Options { fontdb: FONTS.clone(), image_href_resolver: resolver, ..Options::default() };
    Tree::from_str(text, &options).ok()
}

/// As large as fits into `room`, in its middle.
fn draw(tree: &Tree, room: Extent) -> Option<Arc<RenderImage>> {
    /// What every graphics card takes.
    const MOST: u32 = 8192;
    let (width, height) = (room.0.clamp(1, MOST), room.1.clamp(1, MOST));
    let (wide, high) = (tree.size().width(), tree.size().height());
    let scale = (width as f32 / wide).min(height as f32 / high);
    let beside = |whole: u32, own: f32| (whole as f32 - own * scale) / 2.;
    let place =
        Transform::from_row(scale, 0., 0., scale, beside(width, wide), beside(height, high));
    let mut picture = Pixmap::new(width, height)?;
    resvg::render(tree, place, &mut picture.as_mut());
    let pixels = picture.pixels().iter().flat_map(|pixel| {
        let pixel = pixel.demultiply();
        [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
    });
    let image = ui::turned(RgbaImage::from_raw(width, height, pixels.collect())?);
    ui::image(image.into_raw(), width, height)
}

struct Kept {
    of: Picture,
    natural: Natural,
    image: Option<Arc<RenderImage>>,
    /// What makes it, or plays it.
    making: Option<Task<()>>,
    /// In the screen's pixels.
    room: Extent,
}

/// All of a chapter, in order.
pub struct Pictures {
    book: Shared,
    all: Vec<Kept>,
}

impl Pictures {
    pub fn new(book: Shared, all: Vec<(Picture, Natural)>) -> Self {
        let kept = |(of, natural)| Kept { of, natural, image: None, making: None, room: (0, 0) };
        Self { book, all: all.into_iter().map(kept).collect() }
    }

    pub fn of(&self, at: usize) -> Option<&Picture> {
        self.all.get(at).map(|kept| &kept.of)
    }

    pub fn image(&self, at: usize) -> Option<&Arc<RenderImage>> {
        self.all.get(at)?.image.as_ref()
    }

    /// How large it's shown. `room`: how wide it may be; `high`: how high, if it's no drawing. None: it can't be.
    pub fn size(&self, at: usize, room: f32, high: f32) -> Option<(f32, f32)> {
        let Kept { of, natural, .. } = self.all.get(at)?;
        let (own, ratio, is_drawing) = match *natural {
            Natural::Of(width, height) => (Some(width), height / width, false),
            Natural::Shape(width, height) => (None, height / width, true),
            Natural::None => return None,
        };
        let is_drawing = is_drawing || matches!(of.source, Source::Drawing(..));
        let known = |length: Length| (length != Length::Auto).then(|| length.of(room));
        // A part of nobody knows what.
        let high_is = known(of.height).filter(|_| !matches!(of.height, Length::Part(_)));
        let width = known(of.width)
            .or_else(|| high_is.map(|height| height / ratio))
            .or(own)
            .unwrap_or(room);
        let most = known(of.most_width).unwrap_or(room).min(room);
        let mut size = (width.min(most), high_is.unwrap_or(width.min(most) * ratio));
        if !is_drawing && size.1 > high {
            // Its shape stays, unless its width's asked for: then it's in the middle of that.
            if of.width == Length::Auto {
                size.0 *= high / size.1;
            }
            size.1 = high;
        }
        Some((size.0.max(1.), size.1.max(1.)))
    }

    /// It's nearly seen, this large in the screen's pixels.
    pub fn want(&mut self, at: usize, room: Extent, cx: &mut Context<BookReader>) {
        let Some(kept) = self.all.get_mut(at) else { return };
        if kept.room == room {
            return;
        }
        kept.room = room;
        let (book, source) = (self.book.clone(), kept.of.source.clone());
        kept.making = Some(cx.spawn(async move |this, cx| {
            let make = cx.background_spawn(async move {
                let drawn = book.get().picture(&source)?;
                Some(match drawn {
                    Drawn::Pixels(file) => match decode::open(&file, room)? {
                        Opened::Still(it) => Ok(it.image),
                        Opened::Moves => Err(file),
                    },
                    Drawn::Drawing { text, from, .. } => {
                        Ok(draw(&tree(&text, Some((book, from)))?, room)?)
                    }
                })
            });
            match make.await {
                Some(Ok(image)) => drop(show(&this, at, image, cx)),
                Some(Err(file)) => {
                    let frames = decode::play(Arc::new(file), room);
                    decode::follow(frames, |it, cx| show(&this, at, it.image, cx), cx).await;
                }
                // Its place stays empty.
                None => {}
            }
        }));
    }

    fn show(&mut self, at: usize, image: Arc<RenderImage>, cx: &mut App) {
        if let Some(before) = self.all.get_mut(at).and_then(|kept| kept.image.replace(image)) {
            cx.drop_image(before, None);
        }
    }

    /// All but these are far away.
    pub fn keep_only(&mut self, near: Range<usize>, cx: &mut App) {
        for (at, kept) in self.all.iter_mut().enumerate() {
            if !near.contains(&at) && kept.room != (0, 0) {
                (kept.room, kept.making) = ((0, 0), None);
                kept.image.take().into_iter().for_each(|it| cx.drop_image(it, None));
            }
        }
    }
}

/// Says whether there's still somebody to show it to.
fn show(
    this: &WeakEntity<BookReader>,
    at: usize,
    image: Arc<RenderImage>,
    cx: &mut AsyncApp,
) -> bool {
    let show = |this: &mut BookReader, cx: &mut Context<BookReader>| {
        if let Some(page) = this.page_mut() {
            page.pictures.show(at, image, cx);
            cx.notify();
        }
    };
    this.update(cx, show).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(text: &str) -> Option<Vec<u8>> {
        let tree = tree(text, None)?;
        draw(&tree, (8, 4))?.as_bytes(0).map(<[u8]>::to_vec)
    }

    const FRAME: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 1">"#;

    #[test]
    fn a_drawing_is_drawn_as_large_as_asked() {
        // The graphics card has blue first.
        let red = seen(&format!(r##"{FRAME}<rect width="2" height="1" fill="#f00"/></svg>"##));
        assert_eq!(red, Some([0, 0, 255, 255].repeat(32)));
        assert_eq!(seen("not a drawing"), None);
    }

    #[test]
    fn it_reads_nothing_but_the_book() {
        let file = std::env::temp_dir().join(format!("voicaw-drawing-{}.png", std::process::id()));
        RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])).save(&file).unwrap();
        let (path, address) = (file.display().to_string(), format!("file://{}", file.display()));
        let data = "data:image/bmp;base64,Qk06AAAAAAAAADYAAAAoAAAAAQAAAAEAAAABABgAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAA////AA==".to_owned();
        for link in [path, address, data] {
            let text = format!(r#"{FRAME}<image width="2" height="1" href="{link}"/></svg>"#);
            assert_eq!(seen(&text), Some(vec![0; 128]), "{link}");
        }
        std::fs::remove_file(file).unwrap();
    }
}
