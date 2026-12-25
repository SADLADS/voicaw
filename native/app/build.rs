//! A constant per icon (`icon::TRASH`), so a misspelt one doesn't compile, and each icon's SVG.

// How a build script talks to Cargo.
#![allow(clippy::print_stdout)]

use std::{collections::BTreeMap, env, error::Error, fmt::Write, fs, path::Path};

const ICONS: &str = "../assets/icons.json";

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
