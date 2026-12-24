//! For compare/pdf.py: draws page 1 of each PDF given, through `target/release/voicaw-pdf`, into a .ppm
//! beside it, and says how that went.
#![allow(clippy::print_stdout)]

use std::io::Write;
use std::path::Path;
use std::time::Instant;
use std::{env, fs};

use voicaw_pdf::{Document, Error, Part};

/// What `pdftoppm -r 108` draws at.
const SCALE: f32 = 1.5;

fn draw(program: &Path, path: &str) -> Result<String, Error> {
    let bytes = fs::read(path)?;
    let started = Instant::now();
    let mut pdf = Document::open_with(program, &bytes, "")?;
    let opened = started.elapsed();
    let size = pdf.pages()[0];
    let pixels = |points: f32| (points * SCALE).ceil().min(8000.) as u16;
    let (width, height) = (pixels(size.width), pixels(size.height));
    let picture = pdf.draw(Part { page: 0, scale: SCALE, left: 0, top: 0, width, height })?;
    let drawn = started.elapsed() - opened;
    let mut file = fs::File::create(format!("{path}.ours.ppm"))?;
    writeln!(file, "P6 {width} {height} 255")?;
    let rgb: Vec<u8> =
        picture.as_chunks::<4>().0.iter().flat_map(|&[b, g, r, _]| [r, g, b]).collect();
    file.write_all(&rgb)?;
    Ok(format!("ok {} {}", opened.as_micros(), drawn.as_micros()))
}

fn main() {
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/release/voicaw-pdf");
    for path in env::args().skip(1) {
        println!("{path}\t{}", draw(&program, &path).unwrap_or_else(|error| error.to_string()));
    }
}
