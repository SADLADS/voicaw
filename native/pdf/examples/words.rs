//! For compare/pdfText.mjs: what's on the first pages of each PDF given, a line of JSON for each.
#![allow(clippy::print_stdout)]

use std::path::Path;
use std::{env, fs};

use serde_json::{Value, json};
use voicaw_pdf::{Document, Error, Heading, Target};

/// As many as compare/pdfText.mjs asks PDF.js for.
const PAGES: usize = 3;

fn target(target: &Target) -> Value {
    match target {
        Target::Page { page, .. } => json!(page),
        Target::Web(address) => json!(address),
    }
}

fn contents(headings: &[Heading]) -> Value {
    let one = |heading: &Heading| {
        json!([heading.title, heading.target.as_ref().map(target), contents(&heading.under)])
    };
    headings.iter().map(one).collect()
}

fn words(program: &Path, path: &str) -> Result<Value, Error> {
    let mut pdf = Document::open_with(program, &fs::read(path)?, "")?;
    let pages = (0..pdf.pages().len().min(PAGES))
        .map(|page| {
            let (text, links) = pdf.read(page)?;
            let lines: Vec<_> = text.lines.iter().map(|line| &line.text).collect();
            let links: Vec<_> = links.iter().map(|link| target(&link.target)).collect();
            Ok(json!({ "lines": lines, "links": links }))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(json!({ "pages": pages, "contents": contents(&pdf.contents()?) }))
}

fn main() {
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/release/voicaw-pdf");
    for path in env::args().skip(1) {
        let said =
            words(&program, &path).unwrap_or_else(|error| json!({ "error": error.to_string() }));
        println!("{said}");
    }
}
