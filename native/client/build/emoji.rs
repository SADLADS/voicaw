//! Which characters are emoji: the ones the React app's stylesheet gives to the emoji font.

use std::{env, error::Error, fmt::Write, fs, path::Path};

const CSS: &str = "../../client/src/assets/css/twemoji-font.css";

pub fn generate() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={CSS}");
    let css = fs::read_to_string(CSS)?;
    let ranges = css
        .split_once("unicode-range:")
        .and_then(|(_, after)| after.split_once(';'))
        .ok_or("no unicode-range")?
        .0;
    let mut sorted = Vec::new();
    for range in ranges.split(',') {
        let range = range
            .trim()
            .strip_prefix("U+")
            .ok_or(format!("odd range {range}"))?;
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        sorted.push((
            u32::from_str_radix(first, 16)?,
            u32::from_str_radix(last, 16)?,
        ));
    }
    sorted.sort_unstable();
    let mut code = String::from("static RANGES: &[(u32, u32)] = &[\n");
    for (first, last) in sorted {
        writeln!(code, "    (0x{first:x}, 0x{last:x}),")?;
    }
    code.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR")?).join("emoji.rs"), code)?;
    Ok(())
}
