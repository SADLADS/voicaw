//! Fonts a PDF names but doesn't bring along: the computer's own, or `hayro`'s, which know little more
//! than western European letters.

use std::sync::{Arc, OnceLock};

use fontdb::{Database, Family, ID, Query, Stretch, Style, Weight};
use hayro::hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery, StandardFont};
use hayro::hayro_interpret::hayro_cmap::CidFamily;

/// Read when a PDF first needs one, since most don't.
fn computers() -> &'static Database {
    static FONTS: OnceLock<Database> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        fonts
    })
}

/// The same widths as the fonts every PDF program has to have, and far more letters.
const LIKE_HELVETICA: [&str; 3] = ["Arial", "Liberation Sans", "Arimo"];
const LIKE_TIMES: [&str; 3] = ["Times New Roman", "Liberation Serif", "Tinos"];
const LIKE_COURIER: [&str; 3] = ["Courier New", "Liberation Mono", "Cousine"];

struct Wanted<'a> {
    families: &'a [&'a str],
    bold: bool,
    italic: bool,
}

fn standard(font: StandardFont) -> Option<Wanted<'static>> {
    use StandardFont::*;
    let families = match font {
        Helvetica | HelveticaBold | HelveticaOblique | HelveticaBoldOblique => &LIKE_HELVETICA,
        TimesRoman | TimesBold | TimesItalic | TimesBoldItalic => &LIKE_TIMES,
        Courier | CourierBold | CourierOblique | CourierBoldOblique => &LIKE_COURIER,
        // Signs, which other fonts have in other places.
        ZapfDingBats | Symbol => return None,
    };
    Some(Wanted {
        families,
        bold: matches!(
            font,
            HelveticaBold
                | HelveticaBoldOblique
                | TimesBold
                | TimesBoldItalic
                | CourierBold
                | CourierBoldOblique
        ),
        italic: matches!(
            font,
            HelveticaOblique
                | HelveticaBoldOblique
                | TimesItalic
                | TimesBoldItalic
                | CourierOblique
                | CourierBoldOblique
        ),
    })
}

fn like(wanted: &Wanted) -> Option<ID> {
    let families: Vec<_> = wanted.families.iter().map(|name| Family::Name(name)).collect();
    computers().query(&Query {
        families: &families,
        weight: if wanted.bold { Weight::BOLD } else { Weight::NORMAL },
        style: if wanted.italic { Style::Italic } else { Style::Normal },
        stretch: Stretch::Normal,
    })
}

/// `TimesNewRomanPS-BoldMT` and `Times New Roman,Bold` are both of the family `timesnewroman`.
fn plain(name: &str) -> String {
    let family = name.split(['-', ',']).next().unwrap_or(name);
    let family: String =
        family.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    let family = family.strip_suffix("mt").unwrap_or(&family);
    family.strip_suffix("ps").unwrap_or(family).into()
}

fn named(asked: &FallbackFontQuery) -> Option<ID> {
    let names =
        [&asked.post_script_name, &asked.font_name, &asked.font_family].map(|name| name.as_deref());
    let names = || names.iter().flatten().filter(|name| !name.is_empty());
    let exactly = |name: &&str| computers().faces().find(|face| face.post_script_name == *name);
    if let Some(face) = names().find_map(exactly) {
        return Some(face.id);
    }
    let families: Vec<_> = names().map(|name| plain(name)).collect();
    let family = computers()
        .faces()
        .flat_map(|face| &face.families)
        .find(|(family, _)| families.contains(&plain(family)))?;
    like(&Wanted { families: &[&family.0], bold: asked.is_bold, italic: asked.is_italic })
}

/// Chinese, Japanese and Korean ones: Windows', then what Linux systems come with.
fn of_a_script(asked: &FallbackFontQuery) -> Option<ID> {
    let mut families = match asked.character_collection.as_ref()?.family {
        CidFamily::AdobeGB1 => {
            vec![
                "Microsoft YaHei",
                "SimSun",
                "Noto Sans CJK SC",
                "Noto Sans SC",
                "Source Han Sans SC",
            ]
        }
        CidFamily::AdobeCNS1 => {
            vec![
                "Microsoft JhengHei",
                "PMingLiU",
                "Noto Sans CJK TC",
                "Noto Sans TC",
                "Source Han Sans TC",
            ]
        }
        CidFamily::AdobeJapan1 => {
            vec![
                "Yu Gothic",
                "MS Gothic",
                "Noto Sans CJK JP",
                "Noto Sans JP",
                "Source Han Sans JP",
                "IPAGothic",
            ]
        }
        CidFamily::AdobeKorea1 => {
            vec![
                "Malgun Gothic",
                "Noto Sans CJK KR",
                "Noto Sans KR",
                "Source Han Sans KR",
                "NanumGothic",
            ]
        }
        _ => return None,
    };
    // Some of all of them.
    families.extend(["WenQuanYi Micro Hei", "WenQuanYi Zen Hei", "Droid Sans Fallback"]);
    like(&Wanted { families: &families, bold: asked.is_bold, italic: false })
}

fn read(font: ID) -> Option<(FontData, u32)> {
    computers().with_face_data(font, |data, index| (Arc::new(data.to_vec()) as FontData, index))
}

pub(crate) fn find(asked: &FontQuery) -> Option<(FontData, u32)> {
    let (closest, found) = match asked {
        FontQuery::Standard(font) => (*font, None),
        FontQuery::Fallback(asked) => {
            (asked.pick_standard_font(), named(asked).or_else(|| of_a_script(asked)))
        }
    };
    found
        .or_else(|| like(&standard(closest)?))
        .and_then(read)
        .or_else(|| Some(closest.get_font_data()))
}
