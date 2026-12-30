//! Which characters are emoji: the ones the React app's stylesheet gives to the emoji font.

use std::{collections::BTreeMap, env, error::Error, fmt::Write, fs, path::Path};

use serde::Deserialize;
use serde_json::Value;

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
        let range = range.trim().strip_prefix("U+").ok_or(format!("odd range {range}"))?;
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        sorted.push((u32::from_str_radix(first, 16)?, u32::from_str_radix(last, 16)?));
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

const NAMED: &str = "../assets/emoji.json";

/// What `:name:` becomes, and each emoji there's a picture of with its id: both sorted, to search in. And all of them, a
/// table for each kind.
pub fn generate_names() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={NAMED}");
    // Its maps are sorted, as strings are in Rust.
    let all: Value = serde_json::from_str(&fs::read_to_string(NAMED)?)?;
    let mut code = String::new();
    for (table, name) in [("NAMES", "names"), ("DRAWN", "drawn")] {
        let pairs = BTreeMap::<String, String>::deserialize(&all[name])?;
        writeln!(code, "static {table}: [(&str, &str); {}] = [", pairs.len())?;
        for (from, to) in pairs {
            writeln!(code, "    ({from:?}, {to:?}),")?;
        }
        code.push_str("];\n");
    }
    let kinds = BTreeMap::<String, Vec<Value>>::deserialize(&all["kinds"])?;
    for (kind, all) in kinds {
        writeln!(code, "static {}: [Emoji; {}] = [", kind.to_uppercase(), all.len())?;
        for one in all {
            let name = one["name"].as_str().ok_or("no name")?;
            let lists =
                ["keywords", "codes", "looks"].map(|list| Vec::<String>::deserialize(&one[list]));
            let [keywords, codes, looks] = lists;
            writeln!(
                code,
                "    Emoji {{ id: {:?}, name: {name:?}, small: {:?}, keywords: &{:?}, codes: &{:?}, looks: &{:?}, place: {} }},",
                one["id"].as_str().ok_or("no id")?,
                name.to_lowercase(),
                keywords?,
                codes?,
                looks?,
                one["place"],
            )?;
        }
        code.push_str("];\n");
    }
    fs::write(Path::new(&env::var("OUT_DIR")?).join("emoji_names.rs"), code)?;
    Ok(())
}
