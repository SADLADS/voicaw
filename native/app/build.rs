//! A constant per icon (`icon::TRASH`), so a misspelt one doesn't compile, and each icon's SVG.

// How a build script talks to Cargo.
#![allow(clippy::print_stdout)]

use std::{collections::BTreeMap, env, error::Error, fmt::Write, fs, path::Path};

const ICONS: &str = "../assets/icons.json";
/// Across, on a screen that has two of them for each.
const HAT: f64 = 44.;
const CHRISTMAS: &str = "../../client/src/assets/css/christmas.css";
/// Today's own.
const PICTURES: &str = "../../client/src/assets/images";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICONS}");
    let icons: BTreeMap<String, (u32, u32, String)> =
        serde_json::from_str(&fs::read_to_string(ICONS)?)?;
    let mut svgs = BTreeMap::new();
    for (name, (width, height, path)) in &icons {
        // Square, the icon in the middle: the toolkit stretches it to the size it's given.
        let side = width.max(height);
        let (left, top) = ((side - width) / 2, (side - height) / 2);
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-{left} -{top} {side} {side}\">\
             <path d=\"{path}\"/></svg>"
        );
        svgs.insert(name.as_str(), svg);
    }
    // The window's own buttons (DesktopTitleBar.jsx), drawn as lines.
    for (name, path) in [
        ("window-close", "M2.5 2.5l7 7M9.5 2.5l-7 7"),
        ("window-maximise", "M2.5 2.5h7v7h-7z"),
        ("window-minimise", "M2 6h8"),
        ("window-restore", "M2.5 4.5h5v5h-5zM4.5 4.5v-2h5v5h-2"),
    ] {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 12 12\" fill=\"none\" stroke=\"#000\">\
             <path d=\"{path}\"/></svg>"
        );
        svgs.insert(name, svg);
    }
    // The bird, square, in the middle of it, as `contain` has it. Its colour's the theme's.
    let bird = picture("logo-no-border")?;
    let bird = bird.replace("-5.5 -5.5 269.204 253.767", "-5.5 -13.2185 269.204 269.204");
    svgs.insert("bird", bird);
    // What it wears, and the same from behind, for when it turns round.
    for (name, turned, file, left, (width, height)) in [
        ("hat-christmas", "hat-christmas-turned", "logo-christmas-hat", -5.5, (300., 310.267)),
        ("hat-halloween", "hat-halloween-turned", "logo-halloween-hat", -5.5, (269.204, 358.267)),
    ] {
        // It's made into a picture of the size it says: near the one it's drawn at, or its edges are rough.
        let hat = picture(file)?.replacen(
            "<svg ",
            &format!("<svg width=\"{HAT}\" height=\"{}\" ", HAT * height / width),
            1,
        );
        let (start, rest) = hat.split_once('>').ok_or("no svg")?;
        let inside = rest.trim_end().strip_suffix("</svg>").ok_or("no end")?;
        let across = 2. * left + width;
        let behind = format!(
            "{start}><g transform=\"translate({across} 0) scale(-1 1)\">{inside}</g></svg>"
        );
        svgs.insert(name, hat);
        svgs.insert(turned, behind);
    }
    // What a day's line is made of at Christmas.
    println!("cargo:rerun-if-changed={CHRISTMAS}");
    let css = fs::read_to_string(CHRISTMAS)?;
    let start = css.split_once("--xmas-garland: url(\"data:image/svg+xml,");
    let garland = start.and_then(|(_, rest)| rest.split_once("\")")).ok_or("no garland")?.0;
    let garland = garland.replace("%3C", "<").replace("%3E", ">").replace("%23", "#");
    let garland = garland.replacen("width='176' height='30'", "width='352' height='60'", 1);
    svgs.insert("garland", garland);
    let mut names = String::from("pub mod icon {\n");
    // Sorted by name, as the lookup expects.
    let mut files = String::from("static ICONS: &[(&str, &str)] = &[\n");
    for (name, svg) in &svgs {
        let constant = name.replace('-', "_").to_uppercase();
        writeln!(names, "    pub const {constant}: &str = \"icons/{name}.svg\";")?;
        writeln!(files, "    ({name:?}, {svg:?}),")?;
    }
    names.push_str("}\n");
    files.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR")?).join("icons.rs"), names + &files)?;
    Ok(())
}

fn picture(name: &str) -> Result<String, Box<dyn Error>> {
    let file = format!("{PICTURES}/{name}.svg");
    println!("cargo:rerun-if-changed={file}");
    let svg = fs::read_to_string(file)?;
    Ok(svg[svg.find("<svg").ok_or("no svg")?..].trim_end().to_owned())
}
