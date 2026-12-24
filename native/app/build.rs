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
    let mut names = String::from("pub mod icon {\n");
    // Sorted by name, as the lookup expects.
    let mut files = String::from("static ICONS: &[(&str, &str)] = &[\n");
    for (name, (width, height, path)) in &icons {
        let constant = name.replace('-', "_").to_uppercase();
        writeln!(
            names,
            "    pub const {constant}: &str = \"icons/{name}.svg\";"
        )?;
        // Square, the icon in the middle: the toolkit stretches it to the size it's given.
        let side = width.max(height);
        let (left, top) = ((side - width) / 2, (side - height) / 2);
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-{left} -{top} {side} {side}\">\
             <path d=\"{path}\"/></svg>"
        );
        writeln!(files, "    ({name:?}, {svg:?}),")?;
    }
    names.push_str("}\n");
    files.push_str("];\n");
    fs::write(
        Path::new(&env::var("OUT_DIR")?).join("icons.rs"),
        names + &files,
    )?;
    Ok(())
}
