//! The process that draws: opens one PDF, then draws what it's asked for until nobody's asking.

use std::collections::HashMap;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask, TransformExt, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::kurbo::{Affine, BezPath, Point, Rect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{PixmapMut, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};
use skrifa::{FontRef, MetadataProvider};
use voicaw_helper::{Watch, hear, limit_memory, say};

use crate::links::Links;
use crate::talk::{Open, Opened, Request};
use crate::text::{Letter, Writing};
use crate::{MOST_PAGES, Part, Size, Text, fonts};

/// Deep enough for PDFs that put things in things in things.
const STACK: usize = 64 << 20;

/// What a PDF may take. A page's biggest pictures need a few hundred MB.
const MEMORY: usize = 2 << 30;
/// For opening it, or drawing one part of a page.
const TIME: Duration = Duration::from_secs(20);

/// `hayro` keeps every letter and picture it's drawn: forgotten after this many parts.
const REMEMBERED: usize = 64;

/// Draws for the program that started this one, until it's done.
pub fn serve() -> ExitCode {
    let drawing = thread::Builder::new().name("drawing".into()).stack_size(STACK).spawn(|| {
        limit_memory(MEMORY)?;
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
    let watch = Watch::new(TIME)?;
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
    let links = Links::new(&pdf);
    loop {
        let mut drawing = Drawing {
            settings: &settings,
            cache: RenderCache::new(),
            reading: InterpreterCache::new(),
            context: RenderContext::new(0, 0),
            resources: Resources::default(),
        };
        for _ in 0..REMEMBERED {
            let request = match hear::<Request>(from) {
                Ok((request, _)) => request,
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(error) => return Err(error),
            };
            let page = |page: usize| pages.get(page).ok_or(io::ErrorKind::InvalidInput);
            match request {
                Request::Draw(part) => {
                    let page = page(part.page)?;
                    say(to, &(), &watch.timed(|| drawing.draw(page, part))?)?;
                }
                Request::Read(number) => {
                    let page = page(number)?;
                    say(
                        to,
                        &watch.timed(|| {
                            let text = drawing.read(page);
                            let links = links.on(page, &text);
                            (text, links)
                        }),
                        &[],
                    )?;
                }
                Request::Contents => say(to, &watch.timed(|| links.contents()), &[])?,
            }
        }
    }
}

struct Drawing<'a> {
    settings: &'a InterpreterSettings,
    cache: RenderCache<'a>,
    /// The same for reading.
    reading: InterpreterCache<'a>,
    context: RenderContext,
    resources: Resources,
}

impl<'a> Drawing<'a> {
    fn read(&self, page: &'a Page<'a>) -> Text {
        let (width, height) = page.render_dimensions();
        let settings =
            InterpreterSettings { render_content: RenderContent::PAGE, ..self.settings.clone() };
        let mut context = Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0., 0., width.into(), height.into()),
            &self.reading,
            page.xref(),
            settings,
        );
        let mut reading =
            Reading { writing: Writing::default(), page: (width, height), tables: HashMap::new() };
        interpret_page(page, &mut context, &mut reading);
        reading.writing.finish()
    }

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

/// Notes down the letters instead of drawing them.
struct Reading {
    writing: Writing,
    page: (f32, f32),
    /// Which glyph is which letter in the fonts the PDF doesn't say it of.
    tables: HashMap<u128, HashMap<u32, char>>,
}

/// What symbol fonts call their letters, which says nothing.
fn is_private(c: char) -> bool {
    matches!(c, '\u{e000}'..='\u{f8ff}')
}

impl Reading {
    /// What a glyph says: as the PDF has it, or its font, or else its own number.
    fn letter(&mut self, glyph: &Glyph<'_>) -> Option<String> {
        match glyph.as_unicode() {
            Some(BfString::Char(c)) => return Some(c.into()),
            Some(BfString::String(text)) => return Some(text),
            None => {}
        }
        if let Glyph::Outline(glyph) = glyph
            && let Some(font) = glyph.font_data()
        {
            let table = self.tables.entry(font.cache_key).or_insert_with(|| {
                let font = FontRef::new(font.data.as_ref().as_ref()).ok();
                let letters = font.iter().flat_map(|font| font.charmap().mappings());
                // The first of a few is the plain one.
                letters.fold(HashMap::new(), |mut table, (code, glyph)| {
                    if let Some(c) = char::from_u32(code).filter(|c| !is_private(*c)) {
                        table.entry(glyph.to_u32()).or_insert(c);
                    }
                    table
                })
            });
            if !table.is_empty() {
                let letter = table.get(&glyph.glyph_id().to_u32()).map(char::to_string);
                return letter.or_else(|| glyph.outline().is_empty().then(|| " ".into()));
            }
        }
        let code = char::from_u32(glyph.char_code())?;
        matches!(code, ' '..='\u{ff}').then_some(code).filter(|c| !c.is_control()).map(String::from)
    }
}

impl<'a> Device<'a> for Reading {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        let vertical = run.writing_mode() == WritingMode::Vertical;
        for glyph in run.glyphs() {
            let Some(text) = self.letter(glyph) else { continue };
            let width = match &**glyph {
                Glyph::Outline(glyph) => glyph.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            };
            let place = props.transform * glyph.transform();
            let point = |x: f64, y: f64| {
                let point = place * Point::new(x * UNITS, y * UNITS);
                (point.x as f32, point.y as f32)
            };
            let to = |from: (f32, f32), to: (f32, f32)| (to.0 - from.0, to.1 - from.1);
            let width = f64::from(width.unwrap_or(UNITS as f32 / 2.)) / UNITS;
            // Downwards, the line goes through the middle of the letters, and starts at their tops.
            let (from, end, side) = if vertical {
                (
                    point(width / 2., 0.88),
                    point(width / 2., -0.12),
                    to(point(0., 0.), point(1., 0.)),
                )
            } else {
                (point(0., 0.), point(width, 0.), to(point(0., 0.), point(0., 1.)))
            };
            let along = if vertical { to(from, end) } else { to(point(0., 0.), point(1., 0.)) };
            let length = along.0.hypot(along.1);
            let (x, y) = to(from, end);
            // Off the page, cut away: nobody sees it.
            let (across, down) =
                (from.0.min(end.0)..from.0.max(end.0), from.1.min(end.1)..from.1.max(end.1));
            if across.end < 0.
                || across.start > self.page.0
                || down.end < 0.
                || down.start > self.page.1
            {
                continue;
            }
            self.writing.add(Letter {
                text,
                from,
                along: (along.0 / length, along.1 / length),
                width: x.hypot(y),
                size: side.0.hypot(side.1),
                em: length,
                vertical,
            });
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Of a font's height, in a letter's own measure.
const UNITS: f64 = 1000.;
