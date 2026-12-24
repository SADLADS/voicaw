//! The process that draws: opens one PDF, then draws what it's asked for until nobody's asking.

use std::io::{self, BufReader, BufWriter, Read, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use hayro::hayro_interpret::{InterpreterSettings, TransformExt};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{PixmapMut, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};

use crate::limits::{Watch, limit_memory};
use crate::talk::{Open, Opened, hear, say};
use crate::{MOST_PAGES, Part, Size, fonts};

/// Deep enough for PDFs that put things in things in things.
const STACK: usize = 64 << 20;

/// `hayro` keeps every letter and picture it's drawn: forgotten after this many parts.
const REMEMBERED: usize = 64;

/// Draws for the program that started this one, until it's done.
pub fn serve() -> ExitCode {
    let drawing = thread::Builder::new().name("drawing".into()).stack_size(STACK).spawn(|| {
        limit_memory()?;
        run(&mut BufReader::new(io::stdin()), &mut BufWriter::new(io::stdout()))
    });
    match drawing.map(|drawing| drawing.join()) {
        Ok(Ok(Ok(()))) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// What a page says its size is, if that's a size.
fn size(page: &Page) -> Size {
    const MOST: f32 = 20_000.;
    let sensible = |points: f32| if points.is_finite() { points.clamp(1., MOST) } else { 1. };
    let (width, height) = page.render_dimensions();
    Size { width: sensible(width), height: sensible(height) }
}

fn run(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let watch = Watch::new()?;
    let (Open { password }, bytes) = hear(from)?;
    let pdf = match watch.timed(|| Pdf::new_with_password(bytes, &password)) {
        Ok(pdf) => pdf,
        Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
            return say(to, &Opened::NeedsPassword, &[]);
        }
        Err(_) => return say(to, &Opened::Unreadable, &[]),
    };
    let pages = watch.timed(|| pdf.pages());
    if pages.is_empty() {
        return say(to, &Opened::Unreadable, &[]);
    } else if pages.len() > MOST_PAGES {
        return say(to, &Opened::TooManyPages, &[]);
    }
    say(to, &Opened::Pages(pages.iter().map(size).collect()), &[])?;

    let settings =
        InterpreterSettings { font_resolver: Arc::new(fonts::find), ..Default::default() };
    loop {
        let mut drawing = Drawing {
            settings: &settings,
            cache: RenderCache::new(),
            context: RenderContext::new(0, 0),
            resources: Resources::default(),
        };
        for _ in 0..REMEMBERED {
            let part = match hear::<Part>(from) {
                Ok((part, _)) => part,
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(error) => return Err(error),
            };
            let page = pages.get(part.page).ok_or(io::ErrorKind::InvalidInput)?;
            let pixels = watch.timed(|| drawing.draw(page, part))?;
            say(to, &(), &pixels)?;
        }
    }
}

struct Drawing<'a> {
    settings: &'a InterpreterSettings,
    cache: RenderCache<'a>,
    context: RenderContext,
    resources: Resources,
}

impl<'a> Drawing<'a> {
    fn draw(&mut self, page: &'a Page<'a>, part: Part) -> io::Result<Vec<u8>> {
        self.context.reset_and_resize(part.width, part.height);
        let place = Affine::translate((-f64::from(part.left), -f64::from(part.top)))
            * Affine::scale(part.scale.into())
            * page.initial_transform(true).to_kurbo();
        render_into(
            page,
            &self.cache,
            self.settings,
            &RenderSettings::default(),
            &mut self.context,
            place,
        );
        self.context.flush();
        let mut pixels = vec![0; usize::from(part.width) * usize::from(part.height) * 4];
        let target = PixmapMut::new(part.width, part.height, &mut pixels)
            .ok_or_else(|| io::Error::other("nothing to draw on"))?;
        self.context.render_with(
            target,
            &mut self.resources,
            RasterizerSettings { target_init: TargetInit::Clear(WHITE), ..Default::default() },
        );
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        Ok(pixels)
    }
}
