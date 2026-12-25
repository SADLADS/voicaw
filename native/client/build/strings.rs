//! Puts the app's text (client/src/i18n, shared with the React app) into the program as one
//! sorted list per language, so finding a string needs no loading or parsing. What only this app
//! says is in strings/.

use std::{env, error::Error, fmt::Write, fs, path::Path};

use serde_json::Value;

const LANGUAGES: [&str; 4] = ["en-GB", "ru", "ja", "th"];

fn flatten(prefix: &str, value: &Value, into: &mut Vec<(String, String)>) -> Result<(), String> {
    match value {
        Value::Object(children) => children.iter().try_for_each(|(name, child)| {
            let key = if prefix.is_empty() { name.clone() } else { format!("{prefix}.{name}") };
            flatten(&key, child, into)
        }),
        Value::String(text) => {
            into.push((prefix.to_owned(), text.clone()));
            Ok(())
        }
        _ => Err(format!("{prefix} isn't text")),
    }
}

pub fn generate() -> Result<(), Box<dyn Error>> {
    let folder = Path::new("../../client/src/i18n");
    let mut code = String::new();
    for language in LANGUAGES {
        let folder = folder.join(language);
        println!("cargo:rerun-if-changed={}", folder.display());
        let mut strings = Vec::new();
        for file in fs::read_dir(&folder)? {
            let path = file?.path();
            println!("cargo:rerun-if-changed={}", path.display());
            flatten("", &serde_json::from_str(&fs::read_to_string(&path)?)?, &mut strings)?;
        }
        // What only this app says.
        let ours = format!("strings/{language}.json");
        println!("cargo:rerun-if-changed={ours}");
        flatten("", &serde_json::from_str(&fs::read_to_string(ours)?)?, &mut strings)?;
        strings.sort();
        let name = language.replace('-', "_").to_uppercase();
        writeln!(code, "static {name}: &[(&str, &str)] = &{strings:?};")?;
    }
    fs::write(Path::new(&env::var("OUT_DIR")?).join("strings.rs"), code)?;
    Ok(())
}
