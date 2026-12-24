//! The themes' colours and sizes from the React app's stylesheet (Themes in docs/client.md), so
//! both apps always have the same ones: a `Colours` struct with a field per colour token, and one
//! value of it per theme.

use std::{collections::BTreeMap, env, error::Error, fmt::Write, fs, path::Path};

const CSS: &str = "../../client/src/assets/css/voicaw.css";
const THEMES: [&str; 6] = [
    "dark",
    "light",
    "familiar",
    "halloween",
    "christmas",
    "slack",
];

type Tokens = BTreeMap<String, u32>;

/// `#rgb`, `#rrggbb`, `rgb()` or `rgba()` as 0xRRGGBBAA.
fn colour(value: &str) -> Option<u32> {
    if let Some(hex) = value.strip_prefix('#') {
        let digits: String = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect(),
            6 => hex.to_owned(),
            _ => return None,
        };
        return Some(u32::from_str_radix(&digits, 16).ok()? << 8 | 0xff);
    }
    let inside = value
        .strip_prefix("rgba(")
        .or_else(|| value.strip_prefix("rgb("))?;
    let parts: Vec<f32> = inside
        .strip_suffix(')')?
        .split(',')
        .map(|part| part.trim().parse())
        .collect::<Result<_, _>>()
        .ok()?;
    let (channels, alpha) = match parts[..] {
        [r, g, b] => ([r, g, b], 1.),
        [r, g, b, a] => ([r, g, b], a),
        _ => return None,
    };
    let byte = |n: f32| n.round().clamp(0., 255.) as u32;
    let rgb = channels
        .into_iter()
        .fold(0, |all, channel| all << 8 | byte(channel));
    Some(rgb << 8 | byte(alpha * 255.))
}

fn without_comments(css: &str) -> String {
    let mut kept = String::with_capacity(css.len());
    let mut rest = css;
    while let Some((before, after)) = rest.split_once("/*") {
        kept.push_str(before);
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    kept + rest
}

/// The colour tokens of the block whose selector ends with `selector`.
fn block(css: &str, selector: &str) -> Result<Tokens, String> {
    let opening = format!("{selector} {{");
    let start = css
        .find(&opening)
        .ok_or(format!("no block for {selector}"))?
        + opening.len();
    let body = css[start..]
        .split_once('}')
        .ok_or(format!("{selector} never ends"))?
        .0;
    Ok(body
        .split(';')
        .filter_map(|line| line.trim().strip_prefix("--vc-")?.split_once(':'))
        .filter_map(|(name, value)| Some((name.replace('-', "_"), colour(value.trim())?)))
        .collect())
}

/// The sizes (px) and durations (ms) every theme shares, as constants.
fn write_sizes(code: &mut String, css: &str) -> Result<(), Box<dyn Error>> {
    let start = css
        .find("[data-theme-preview=\"dark\"] {")
        .ok_or("no block for dark")?;
    let body = css[start..].split_once('}').ok_or("dark never ends")?.0;
    for line in body.split(';') {
        let Some((name, value)) = line
            .trim()
            .strip_prefix("--vc-")
            .and_then(|l| l.split_once(':'))
        else {
            continue;
        };
        let value = value.trim();
        let Some(number) = value
            .strip_suffix("px")
            .or_else(|| value.strip_suffix("ms"))
        else {
            continue;
        };
        let Ok(number) = number.parse::<f32>() else {
            continue;
        };
        let name = name.replace('-', "_").to_uppercase();
        writeln!(code, "pub const {name}: f32 = {number:?};")?;
    }
    Ok(())
}

fn write_theme(code: &mut String, name: &str, tokens: &Tokens) -> std::fmt::Result {
    writeln!(code, "static {}: Colours = Colours {{", name.to_uppercase())?;
    for (token, value) in tokens {
        writeln!(code, "    {token}: Colour(0x{value:08x}),")?;
    }
    writeln!(code, "}};")
}

pub fn generate() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={CSS}");
    let css = without_comments(&fs::read_to_string(CSS)?);
    let preview = |name: &str| format!("[data-theme-preview=\"{name}\"]");

    let dark = block(&css, &preview("dark"))?;
    let mut code = String::from("#[derive(Debug)]\npub struct Colours {\n");
    for token in dark.keys() {
        writeln!(code, "    pub {token}: Colour,")?;
    }
    code.push_str("}\n");
    // What a theme leaves out is Dark's, as in the stylesheet.
    let over_dark = |own: Tokens| dark.clone().into_iter().chain(own).collect::<Tokens>();
    for name in THEMES {
        write_theme(&mut code, name, &over_dark(block(&css, &preview(name))?))?;
    }
    // Slack's sidebar and top bar have colours of their own.
    let side = " :is(.theme-preview-rail, .theme-preview-side)";
    let slack = over_dark(block(&css, &preview("slack"))?);
    let side = block(&css, &format!("{}{side}", preview("slack")))?;
    write_theme(
        &mut code,
        "slack_side",
        &slack.into_iter().chain(side).collect(),
    )?;
    write_sizes(&mut code, &css)?;
    fs::write(Path::new(&env::var("OUT_DIR")?).join("colours.rs"), code)?;
    Ok(())
}
