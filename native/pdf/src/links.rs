//! Where a PDF's links and its list of contents go: another place in it, or an address on the web.
//! Anything else a PDF can ask for (running a program or a script, sending a form, opening a file) isn't
//! a link here.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, ObjectIdentifier, Rect};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::Point;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::text::{Quad, Text};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    /// `top`: how far down the page, in points, if it says.
    Page { page: usize, top: Option<f32> },
    /// `http:`, `https:` or `mailto:`, nothing else.
    Web(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub place: Quad,
    pub target: Target,
}

/// A line of a PDF's list of contents, and those under it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heading {
    pub title: String,
    pub target: Option<Target>,
    pub under: Vec<Heading>,
}

/// For files made to go round in circles, or on for ever.
const DEEPEST: usize = 32;
const MOST: usize = 20_000;

pub(crate) struct Links<'a> {
    pdf: &'a Pdf,
    root: Dict<'a>,
    /// Which page is which object. Made when first needed, as is `named`.
    numbers: OnceCell<HashMap<ObjectIdentifier, usize>>,
    named: OnceCell<HashMap<Vec<u8>, Array<'a>>>,
}

/// The places links may go to outside: `client/src/components/PdfReader.jsx`, `OUTSIDE_LINK`.
fn web(address: &str) -> Option<Target> {
    let address = address.trim();
    let starts = |with: &str| {
        address.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    if address.contains(|c: char| c.is_control()) {
        None
    } else if ["http://", "https://", "mailto:"].into_iter().any(starts) {
        Some(Target::Web(address.replace(' ', "%20")))
    } else if starts("www.") {
        Some(Target::Web(format!("http://{address}")))
    } else {
        None
    }
}

/// Text in a PDF's own parts: UTF-16 or UTF-8 if it says so, or else PDF's own way, nearly Latin-1.
fn text(bytes: &[u8]) -> String {
    const OTHERS: [char; 41] = [
        '\u{2d8}', '\u{2c7}', '\u{2c6}', '\u{2d9}', '\u{2dd}', '\u{2db}', '\u{2da}', '\u{2dc}',
        // From 0x80.
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', '\u{fffd}', '€',
    ];
    let wide = |rest: &[u8], from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks().0.iter().map(|pair| from(*pair)).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes
            .iter()
            .map(|&byte| match byte {
                0x18..=0x1f => OTHERS[usize::from(byte - 0x18)],
                0x80..=0xa0 => OTHERS[usize::from(byte - 0x80) + 8],
                _ => byte.into(),
            })
            .collect(),
    };
    text.chars().filter(|c| !c.is_control()).collect::<String>().trim().into()
}

/// The address a script opens, if that's all it does (as PDF.js has it).
fn opened_by(script: &str) -> Option<&str> {
    static OPENS: OnceLock<Option<Regex>> = OnceLock::new();
    let opens = OPENS.get_or_init(|| {
        Regex::new(r#"^\s*(?:app\.launchURL|window\.open|xfa\.host\.gotoURL)\((?:'|")([^'"]*)(?:'|")(?:,\s*\w+\)|\))"#).ok()
    });
    Some(opens.as_ref()?.captures(script)?.get(1)?.as_str())
}

/// Addresses written out in the text.
fn written(line: &str) -> impl Iterator<Item = (std::ops::Range<usize>, Target)> {
    static ADDRESS: OnceLock<Option<Regex>> = OnceLock::new();
    let address = ADDRESS.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:(?:https?://|mailto:|www\.)[^\s<>]*[^\s<>\p{P}]/?|(?P<mail>[\p{L}\p{N}][\p{L}\p{N}._%+-]*@[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)*\.\p{L}{2,}))",
        )
        .ok()
    });
    address.iter().flat_map(|address| address.captures_iter(line)).filter_map(|found| {
        let whole = found.get(0)?;
        let target = match found.name("mail") {
            Some(mail) => web(&format!("mailto:{}", mail.as_str())),
            None => web(whole.as_str()),
        };
        Some((whole.range(), target?))
    })
}

fn overlap(a: &Quad, b: &Quad) -> bool {
    let range = |quad: &Quad, of: fn(&(f32, f32)) -> f32| {
        quad.iter().map(of).fold((f32::MAX, f32::MIN), |(from, to), at| (from.min(at), to.max(at)))
    };
    let across = |of| {
        let (a, b) = (range(a, of), range(b, of));
        a.0 < b.1 && b.0 < a.1
    };
    across(|point| point.0) && across(|point| point.1)
}

impl<'a> Links<'a> {
    pub(crate) fn new(pdf: &'a Pdf) -> Self {
        let root = pdf.xref().get(pdf.xref().root_id()).unwrap_or_else(Dict::empty);
        Self { pdf, root, numbers: OnceCell::new(), named: OnceCell::new() }
    }

    fn page(&self, page: ObjRef) -> Option<usize> {
        let numbers = self.numbers.get_or_init(|| {
            let pages = self.pdf.pages().iter().enumerate();
            pages.filter_map(|(i, page)| Some((page.raw().obj_id()?, i))).collect()
        });
        numbers.get(&page.into()).copied()
    }

    /// Everything in a tree of names.
    fn names(tree: &Dict<'a>, depth: usize, named: &mut HashMap<Vec<u8>, Array<'a>>) {
        if depth > DEEPEST || named.len() > MOST {
            return;
        }
        if let Some(names) = tree.get::<Array>("Names") {
            let mut names = names.iter::<Object>();
            while let (Some(name), Some(place)) = (names.next(), names.next()) {
                if let (Object::String(name), Some(place)) = (name, Self::place(place)) {
                    named.insert(name.as_bytes().to_vec(), place);
                }
            }
        }
        for tree in tree.get::<Array>("Kids").iter().flat_map(Array::filter_iter::<Dict>) {
            Self::names(&tree, depth + 1, named);
        }
    }

    /// A place, which may be wrapped up.
    fn place(place: Object<'a>) -> Option<Array<'a>> {
        match place {
            Object::Array(place) => Some(place),
            Object::Dict(wrapped) => wrapped.get("D"),
            _ => None,
        }
    }

    fn named(&self, name: &[u8]) -> Option<Array<'a>> {
        let named = self.named.get_or_init(|| {
            let mut named = HashMap::new();
            if let Some(places) = self.root.get::<Dict>("Dests") {
                for name in places.keys() {
                    if let Some(place) = places.get::<Object>(&name).and_then(Self::place) {
                        named.insert(name.as_ref().to_vec(), place);
                    }
                }
            }
            if let Some(tree) = self.root.get::<Dict>("Names").and_then(|names| names.get("Dests"))
            {
                Self::names(&tree, 0, &mut named);
            }
            named
        });
        named.get(name).cloned()
    }

    fn inside(&self, place: Object<'a>) -> Option<Target> {
        let place = match place {
            Object::Name(name) => self.named(name.as_ref())?,
            Object::String(name) => self.named(name.as_bytes())?,
            place => Self::place(place)?,
        };
        let page = match place.raw_iter().next()? {
            MaybeRef::Ref(page) => self.page(page)?,
            MaybeRef::NotRef(page) => usize::try_from(page.into_i32()?).ok()?,
        };
        let on = self.pdf.pages().get(page)?;
        let rest: Vec<Object> = place.iter::<Object>().skip(1).collect();
        let number = |i: usize| rest.get(i).cloned().and_then(Object::into_f32);
        let how = rest.first().cloned().and_then(Object::into_name);
        let top = match how.as_ref().map(|how| how.as_str()) {
            Some("XYZ") => number(2).map(|top| (number(1).unwrap_or(0.), top)),
            Some("FitH" | "FitBH") => number(1).map(|top| (0., top)),
            Some("FitR") => number(4).map(|top| (number(1).unwrap_or(0.), top)),
            _ => None,
        };
        let top = top.map(|(x, y)| {
            let point = on.initial_transform(true).to_kurbo() * Point::new(x.into(), y.into());
            (point.y as f32).clamp(0., on.render_dimensions().1.max(0.))
        });
        Some(Target::Page { page, top })
    }

    fn part(&self, part: &Dict<'a>) -> Option<Target> {
        let page = self.page(part.get_ref("Pg")?)?;
        Some(Target::Page { page, top: None })
    }

    /// Where a link or heading goes.
    fn target(&self, of: &Dict<'a>) -> Option<Target> {
        if let Some(place) = of.get::<Object>("Dest") {
            return self.inside(place);
        }
        let Some(action) = of.get::<Dict>("A") else {
            // Or a part of what's written there (a chapter), which is on a page.
            return self.part(&of.get("SE")?);
        };
        let string = |of: &Dict, name: &str| match of.get::<Object>(name)? {
            Object::String(string) => Some(text(string.as_bytes())),
            _ => None,
        };
        match action.get::<Object>("S")?.into_name()?.as_str() {
            "GoTo" => self.inside(action.get("D")?),
            "URI" => {
                let address = string(&action, "URI")?;
                // It may be from an address given for the whole PDF.
                let base = || string(&self.root.get::<Dict>("URI")?, "Base");
                web(&address).or_else(|| {
                    let from = url::Url::parse(&base()?).ok()?;
                    web(from.join(&address).ok()?.as_str())
                })
            }
            // Another PDF, which can be on the web.
            "GoToR" => {
                let file = string(&action, "F")
                    .or_else(|| action.get::<Dict>("F").and_then(|file| string(&file, "F")))?;
                web(&file)
            }
            "JavaScript" => {
                let script = string(&action, "JS").or_else(|| {
                    let script = action.get::<Object>("JS")?.into_stream()?;
                    Some(text(&script.decoded().ok()?))
                })?;
                web(opened_by(&script)?)
            }
            _ => None,
        }
    }

    /// The links on a page: its own, then addresses written out in its text that aren't one.
    pub(crate) fn on(&self, page: &Page<'a>, text: &Text) -> Vec<Link> {
        const HIDDEN: i32 = 1 << 1;
        let place = page.initial_transform(true).to_kurbo();
        let notes = page.raw().get::<Array>("Annots");
        let mut links: Vec<_> = notes
            .iter()
            .flat_map(Array::filter_iter::<Dict>)
            .take(MOST)
            .filter(|note| {
                let kind = note.get::<Object>("Subtype").and_then(Object::into_name);
                kind.is_some_and(|kind| kind.as_str() == "Link")
                    && note.get::<Object>("F").and_then(Object::into_i32).unwrap_or(0) & HIDDEN == 0
            })
            .filter_map(|note| {
                let area = note.get::<Rect>("Rect")?;
                let corner = |x: f64, y: f64| {
                    let point = place * Point::new(x, y);
                    (point.x as f32, point.y as f32)
                };
                let place = [
                    corner(area.x0, area.y1),
                    corner(area.x1, area.y1),
                    corner(area.x1, area.y0),
                    corner(area.x0, area.y0),
                ];
                Some(Link { place, target: self.target(&note)? })
            })
            .collect();
        let own = links.len();
        for line in &text.lines {
            for (bytes, target) in written(&line.text) {
                let from = line.text[..bytes.start].chars().count();
                let chars = from..from + line.text[bytes].chars().count();
                let Some(place) = line.quad(chars) else { continue };
                if !links[..own].iter().any(|link| overlap(&link.place, &place)) {
                    links.push(Link { place, target });
                }
            }
        }
        links
    }

    pub(crate) fn contents(&self) -> Vec<Heading> {
        let Some(contents) = self.root.get::<Dict>("Outlines") else { return Vec::new() };
        self.under(&contents, 0, &mut HashSet::new())
    }

    fn under(
        &self,
        parent: &Dict<'a>,
        depth: usize,
        seen: &mut HashSet<Option<ObjectIdentifier>>,
    ) -> Vec<Heading> {
        let mut headings = Vec::new();
        let mut next = parent.get::<Dict>("First").filter(|_| depth < DEEPEST);
        while let Some(heading) = next {
            if seen.len() > MOST || !seen.insert(heading.obj_id()) {
                break;
            }
            let title = match heading.get::<Object>("Title") {
                Some(Object::String(title)) => text(title.as_bytes()),
                _ => String::new(),
            };
            let under = self.under(&heading, depth + 1, seen);
            headings.push(Heading { title, target: self.target(&heading), under });
            next = heading.get("Next");
        }
        headings
    }
}
