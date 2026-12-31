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
    // Whoever hears nobody (`.headphones-icon.slashed` in voice.css): a line across, 2 px wide at either size, with a gap
    // beside it.
    let (width, height, headphones) = icons.get("headphones").ok_or("no headphones")?;
    for (name, size) in [
        ("headphones-slash-small", 12.),
        ("headphones-slash", 17.),
        ("headphones-slash-large", 20.),
    ] {
        let pixel = f64::from(*height) / size;
        let (left, middle) = (f64::from(height - width) / 2., f64::from(*height) / 2.);
        let line = |wide: f64, more: f64, fill: &str| {
            let (wide, high) = (wide * pixel, f64::from(*height) * 1.1 + more * pixel);
            format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{wide}\" height=\"{high}\" rx=\"{}\" fill=\"{fill}\" \
                 transform=\"rotate(-45 {middle} {middle})\"/>",
                middle - wide / 2.,
                middle - high / 2.,
                wide / 2.,
            )
        };
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {height} {height}\"><mask id=\"gap\" \
             maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{height}\" height=\"{height}\">\
             <rect width=\"{height}\" height=\"{height}\" fill=\"#fff\"/>{}</mask>\
             <g mask=\"url(#gap)\"><path transform=\"translate({left} 0)\" d=\"{headphones}\"/></g>{}</svg>",
            line(5., 3., "#000"),
            line(2., 0., "#000"),
        );
        svgs.insert(name, svg);
    }
    // Whether somebody's here (STATUS ICONS in voicaw.css), and what's cut out of their picture round it: a square on its
    // corner, so and so wide, in the middle of as many whole pixels.
    for (name, side, room) in [
        ("status-tiny", 7., 10),
        ("status-tiny-hole", 11., 16),
        ("status-small", 8., 12),
        ("status-small-hole", 12., 18),
        ("status-large", 9., 13),
        ("status-large-hole", 13., 19),
        ("status-menu", 11., 16),
        ("status-menu-hole", 17., 26),
    ] {
        let (middle, half) = (f64::from(room) / 2., side * std::f64::consts::FRAC_1_SQRT_2);
        let (from, to) = (middle - half, middle + half);
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {room} {room}\">\
             <path d=\"M{middle} {from}L{to} {middle}L{middle} {to}L{from} {middle}Z\"/></svg>"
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
    // A count at Christmas: a ball, its cap above it.
    let of = |name: &str| {
        let rest = css.split_once(&format!("{name}: ")).ok_or("no such colour")?.1;
        Ok::<_, Box<dyn Error>>(rest.split_once(';').ok_or("no end")?.0)
    };
    let [dark, light] = [of("--xmas-cap-dark")?, of("--xmas-cap-light")?];
    for (name, ball) in [("bauble", "--xmas-ruby"), ("bauble-gold", "--xmas-bauble-gold")] {
        let [ball, deep] = [of(ball)?, of(&format!("{ball}-deep"))?];
        let shine = [1, 3, 5].map(|at| mixed(&ball[at..at + 2], 0.8).to_string()).join(",");
        let bauble = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"72\" height=\"88\" viewBox=\"0 0 18 22\"><defs>\
             <radialGradient id=\"ball\" gradientUnits=\"userSpaceOnUse\" cx=\"6.12\" cy=\"9.04\" r=\"17.57\">\
             <stop offset=\"0.08\" stop-color=\"rgb({shine})\"/><stop offset=\"0.44\" stop-color=\"{ball}\"/>\
             <stop offset=\"1\" stop-color=\"{deep}\"/></radialGradient><linearGradient id=\"cap\">\
             <stop stop-color=\"{dark}\"/><stop offset=\"0.5\" stop-color=\"{light}\"/>\
             <stop offset=\"1\" stop-color=\"{dark}\"/></linearGradient></defs>\
             <rect x=\"5.5\" width=\"7\" height=\"4.5\" rx=\"1\" fill=\"url(#cap)\"/>\
             <circle cx=\"9\" cy=\"13\" r=\"9\" fill=\"url(#ball)\"/></svg>"
        );
        svgs.insert(name, bauble);
    }
    let mut names = String::from("pub mod icon {\n");
    // Sorted by name, as the lookup expects.
    let mut files = String::from("static ICONS: &[(&str, &str)] = &[\n");
    for (name, svg) in &svgs {
        let constant = name.replace('-', "_").to_uppercase();
        writeln!(names, "    pub const {constant}: &str = \"icons/{name}.svg\";")?;
        writeln!(files, "    ({name:?}, {svg:?}),")?;
    }
    // They're drawn as squares, as wide as the wider side is.
    names.push_str(
        "    /// How much wider than high one is, to be drawn as high as letters. 1 if it isn't.\n    \
         pub fn wide(path: &str) -> f32 {\n        match path {\n",
    );
    for (name, (width, height, _)) in icons.iter().filter(|(_, (width, height, _))| width > height)
    {
        writeln!(names, "            \"icons/{name}.svg\" => {width}. / {height}.,")?;
    }
    names.push_str("            _ => 1.,\n        }\n    }\n}\n");
    files.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR")?).join("icons.rs"), names + &files)?;
    Ok(())
}

/// A part of a colour with white over it, `white` of it.
fn mixed(part: &str, white: f64) -> u8 {
    let part = f64::from(u8::from_str_radix(part, 16).unwrap_or_default());
    (part + (255. - part) * white).round() as u8
}

fn picture(name: &str) -> Result<String, Box<dyn Error>> {
    let file = format!("{PICTURES}/{name}.svg");
    println!("cargo:rerun-if-changed={file}");
    let svg = fs::read_to_string(file)?;
    Ok(svg[svg.find("<svg").ok_or("no svg")?..].trim_end().to_owned())
}
