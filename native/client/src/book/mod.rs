//! Books (EPUB): a `.zip` with a file in it that says what the others are (`client/src/services/epub/epubPackage.js`).
//! Anybody can have made one, so nothing in it is believed: not how large it is, nor what kind.

mod chapter;
mod page;
mod sheet;
mod style;
mod zip;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, ErrorKind, Read, Seek};
use std::sync::{Arc, LazyLock};

use regex::Regex;
use roxmltree::{Document, Node};

pub use chapter::{
    Cell, Chapter, Flow, Frame, Inset, Link, Look, OBJECT, Picture, Piece, Source, Table, Text,
    What,
};
use chapter::{Made, chapter};
use page::{At, Page, xml};
use sheet::Sheet;
pub use style::{Align, Family, Length, Sides};
use zip::decoded;
pub use zip::{Zip, plain_path};

const MOST_FILES: u64 = 20_000;
const MOST_CHAPTERS: usize = 5_000;
/// Of a file that says what's in the book.
const MOST_TEXT: u64 = 5 * 1024 * 1024;
const MOST_COVER: u64 = 20 * 1024 * 1024;
const MOST_PAGE: u64 = 10 * 1024 * 1024;
const MOST_SHEET: u64 = 2 * 1024 * 1024;
const MOST_DRAWING: u64 = 5 * 1024 * 1024;
/// Of a drawing's elements.
const MOST_PARTS: u64 = 100_000;
const MOST_PICTURE: u64 = 50 * 1024 * 1024;
/// Of what's in its contents, and how deep.
const MOST_ENTRIES: usize = 5_000;
const DEEPEST_ENTRY: usize = 100;

/// One of a book's contents.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub label: String,
    /// None if it leads to none.
    pub chapter: Option<usize>,
    /// What in it.
    pub place: String,
    pub under: Vec<Entry>,
}

/// A picture of the book's own.
pub enum Drawn {
    /// PNG, JPEG, GIF or WebP.
    Pixels(Vec<u8>),
    /// SVG.
    Drawing {
        text: String,
        /// Where it is, which its own pictures' links are from.
        from: String,
        /// Or it's as wide as there's room.
        has_width: bool,
    },
}

struct Item {
    id: String,
    path: String,
    /// Which kind it says it is.
    kind: String,
    is_contents: bool,
    is_cover: bool,
}

pub struct Book<File> {
    zip: Zip<File>,
    /// Of `items`: those that are read, in order.
    chapters: Vec<usize>,
    items: Vec<Item>,
    cover: Option<usize>,
    title: Option<String>,
    author: Option<String>,
    /// Of `items`: its contents as they were before EPUB 3.
    old_contents: Option<usize>,
    /// Those that have been read.
    sheets: HashMap<String, Arc<Sheet>>,
}

fn broken() -> io::Error {
    ErrorKind::InvalidData.into()
}

/// Whatever they call where such names are from.
fn named<'a, 'b>(document: &'a Document<'b>, name: &'a str) -> impl Iterator<Item = Node<'a, 'b>> {
    document.descendants().filter(move |node| node.is_element() && node.tag_name().name() == name)
}

fn is_site(link: &str) -> bool {
    static SITE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?i:[a-z][a-z0-9+.-]*:|//)").expect("it's a pattern"));
    SITE.is_match(link)
}

/// Where a link in a file of the book's leads, in the book, and what in that. None if that's another site.
fn target(from: &str, link: &str) -> Option<(String, String)> {
    let link = link.trim();
    if is_site(link) {
        return None;
    }
    let (link, place) = link.split_once('#').unwrap_or((link, ""));
    let place = decoded(place).into_owned();
    let link = link.split('?').next().unwrap_or_default();
    if link.is_empty() {
        return Some((from.to_owned(), place));
    }
    let folder = from.rfind('/').map_or("", |end| &from[..=end]);
    let path = if link.starts_with('/') { link.to_owned() } else { format!("{folder}{link}") };
    Some((plain_path(&path), place))
}

/// What it is by its first bytes, whatever the book says.
fn is_pixels(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
}

/// Its text on one line.
fn label(page: &Page, at: At) -> String {
    page.text(at).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text<File: Read + Seek>(zip: &mut Zip<File>, path: &str, most: u64) -> io::Result<String> {
    let text = zip.file(path, most)?;
    let text = String::from_utf8_lossy(&text);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

impl<File: Read + Seek> Book<File> {
    pub fn open(file: File) -> io::Result<Self> {
        let mut zip = Zip::open(file, MOST_FILES)?;
        let container = text(&mut zip, "META-INF/container.xml", MOST_TEXT)?;
        let place = xml(&container).and_then(|container| {
            let mut places =
                named(&container, "rootfile").filter_map(|it| it.attribute("full-path"));
            places.find(|place| !place.is_empty()).map(plain_path)
        });
        let place = place.ok_or_else(broken)?;
        let package = text(&mut zip, &place, MOST_TEXT)?;
        let package = xml(&package).ok_or_else(broken)?;

        let mut items: Vec<Item> = Vec::new();
        for item in named(&package, "item") {
            let get = |name| item.attribute(name).filter(|it| !it.is_empty());
            let (Some(id), Some(link)) = (get("id"), get("href")) else { continue };
            let Some((path, _)) = target(&place, link) else { continue };
            let is = |what: &str| {
                get("properties").is_some_and(|all| all.split_whitespace().any(|one| one == what))
            };
            let item = Item {
                id: id.to_owned(),
                path,
                kind: get("media-type").unwrap_or_default().to_ascii_lowercase(),
                is_contents: is("nav"),
                is_cover: is("cover-image"),
            };
            match items.iter_mut().find(|it| it.id == item.id) {
                Some(before) => *before = item,
                None => items.push(item),
            }
        }
        let of = |id: &str| items.iter().position(|item| item.id == id);
        let chapters: Vec<_> = named(&package, "itemref")
            .filter_map(|chapter| of(chapter.attribute("idref")?))
            .filter(|at| zip.find(&items[*at].path).is_some())
            .collect();
        if chapters.len() > MOST_CHAPTERS {
            return Err(broken());
        }
        let said = named(&package, "meta")
            .find(|meta| meta.attribute("name") == Some("cover"))
            .and_then(|meta| meta.attribute("content"));
        // Some name its file rather than its id.
        let ends = |said: &str| {
            items.iter().position(|item| !said.is_empty() && item.path.ends_with(said))
        };
        let cover = (items.iter().position(|item| item.is_cover))
            .or_else(|| said.and_then(of))
            .or_else(|| said.and_then(ends));
        let old_contents = named(&package, "spine")
            .next()
            .and_then(|spine| of(spine.attribute("toc")?))
            .or_else(|| items.iter().position(|item| item.kind == "application/x-dtbncx+xml"));
        let first = |name| {
            let node = named(&package, name).next()?;
            let text = node.descendants().filter(Node::is_text).filter_map(|it| it.text());
            let text = text.collect::<String>().trim().to_owned();
            Some(text).filter(|text| !text.is_empty())
        };
        let (title, author) = (first("title"), first("creator"));
        let sheets = HashMap::new();
        Ok(Self { zip, chapters, items, cover, title, author, old_contents, sheets })
    }

    /// Where its cover is: what it says is that, or else the first picture on a first page that's called a cover.
    pub fn cover_path(&mut self) -> Option<String> {
        if let Some(cover) = self.cover.map(|at| &self.items[at].path)
            && self.zip.find(cover).is_some()
        {
            return Some(cover.clone());
        }
        let first = &self.items[*self.chapters.first()?];
        let called = format!("{} {}", first.id, first.path).to_ascii_lowercase();
        if !called.contains("cover") {
            return None;
        }
        let path = first.path.clone();
        let page = text(&mut self.zip, &path, MOST_TEXT).ok()?;
        let links = pictures(&page).into_iter().filter_map(|link| Some(target(&path, &link)?.0));
        links.into_iter().find(|link| self.zip.find(link).is_some())
    }

    /// Its cover's file: it may be anything.
    pub fn cover(&mut self) -> Option<Vec<u8>> {
        let path = self.cover_path()?;
        self.zip.file(&path, MOST_COVER).ok()
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn author(&self) -> Option<&str> {
        self.author.as_deref()
    }

    /// How many chapters there are.
    pub fn chapters(&self) -> usize {
        self.chapters.len()
    }

    /// Which chapter each file is: the first, if it's there more than once.
    fn places(&self) -> HashMap<String, usize> {
        let paths = self.chapters.iter().map(|at| self.items[*at].path.clone());
        // Of two of the same name the last counts.
        paths.enumerate().map(|(at, path)| (path, at)).rev().collect()
    }

    /// From its page of contents, or from what books had before those. Empty if it has neither.
    pub fn contents(&mut self) -> Vec<Entry> {
        let chapters = self.places();
        let new = self.items.iter().find(|item| item.is_contents).map(|item| item.path.clone());
        if let Some(from) = new {
            let page = Page::read(&text(&mut self.zip, &from, MOST_TEXT).unwrap_or_default());
            let is_contents = |nav: &At| {
                let kinds = page.attribute(*nav, "epub:type").unwrap_or_default();
                kinds.split_whitespace().any(|kind| kind == "toc")
            };
            let nav = page.named("nav").find(is_contents).or_else(|| page.named("nav").next());
            let list = nav.and_then(|nav| page.elements(nav).find(|at| page.name(*at) == "ol"));
            if let Some(list) = list {
                let mut reads = Entries { page: &page, from: &from, chapters: &chapters, count: 0 };
                return reads.list(list, 0);
            }
        }
        let Some(from) = self.old_contents.map(|at| self.items[at].path.clone()) else {
            return Vec::new();
        };
        let text = text(&mut self.zip, &from, MOST_TEXT).unwrap_or_default();
        if xml(&text).is_none() {
            return Vec::new();
        }
        let page = Page::read(&text);
        let mut reads = Entries { page: &page, from: &from, chapters: &chapters, count: 0 };
        page.named("navMap").next().map(|map| reads.points(map, 0)).unwrap_or_default()
    }

    /// `size`: how large its text is.
    pub fn chapter(&mut self, number: usize, size: f32) -> io::Result<Chapter> {
        let at = *self.chapters.get(number).ok_or(ErrorKind::NotFound)?;
        let path = self.items[at].path.clone();
        let page = Page::read(&text(&mut self.zip, &path, MOST_PAGE)?);
        let mut sheets = Vec::new();
        let head = page.named("head").next();
        for at in head.into_iter().flat_map(|head| page.elements(head)) {
            let is_sheet = || {
                let kinds = page.attribute(at, "rel").unwrap_or_default();
                kinds.split_whitespace().any(|kind| kind.eq_ignore_ascii_case("stylesheet"))
            };
            match page.name(at) {
                "style" => sheets.push(Arc::new(Sheet::read(&page.text(at)))),
                "link" if is_sheet() => {
                    let link = page.attribute(at, "href").unwrap_or_default();
                    sheets.extend(target(&path, link).map(|(sheet, _)| self.sheet(sheet)));
                }
                _ => {}
            }
        }
        let chapters = self.places();
        let link = |link: &str| {
            let link = link.trim();
            let start = link.split(':').next().unwrap_or_default();
            let is_shown =
                ["http", "https", "mailto"].iter().any(|it| start.eq_ignore_ascii_case(it));
            if is_site(link) {
                return (is_shown && start.len() < link.len()).then(|| Link::Web(link.to_owned()));
            }
            let (to, place) = target(&path, link)?;
            chapters.get(&to).map(|chapter| Link::Place(*chapter, place))
        };
        let zip = RefCell::new(&mut self.zip);
        // Those that can be shown, and those that can't.
        let known = RefCell::new(HashMap::new());
        let file = |link: &str| {
            let file = target(&path, link)?.0;
            let mut known = known.borrow_mut();
            let is_shown = known
                .entry(file.clone())
                .or_insert_with(|| picture(&mut zip.borrow_mut(), &file).is_some());
            is_shown.then_some(file)
        };
        Ok(chapter(&Made {
            page: &page,
            sheets: &sheets,
            size,
            link: &link,
            file: &file,
            path: &path,
        }))
    }

    fn sheet(&mut self, path: String) -> Arc<Sheet> {
        if let Some(sheet) = self.sheets.get(&path) {
            return sheet.clone();
        }
        let text = text(&mut self.zip, &path, MOST_SHEET).unwrap_or_default();
        let sheet = Arc::new(Sheet::read(&text));
        self.sheets.insert(path, sheet.clone());
        sheet
    }

    /// None if it isn't one that's shown.
    pub fn picture(&mut self, source: &Source) -> Option<Drawn> {
        match source {
            Source::Drawing(drawing, from) => drawn(drawing.clone(), from.clone()),
            Source::File(path) => picture(&mut self.zip, path),
        }
    }

    /// Of a picture in a drawing at `from`: only the book's own, and no drawings.
    pub fn picture_in(&mut self, from: &str, link: &str) -> Option<Vec<u8>> {
        let (path, _) = target(from, link)?;
        self.zip.file(&path, MOST_PICTURE).ok().filter(|bytes| is_pixels(bytes))
    }
}

fn picture<File: Read + Seek>(zip: &mut Zip<File>, path: &str) -> Option<Drawn> {
    static DRAWING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<svg[\s>]").expect("it's a pattern"));
    let bytes = zip.file(path, MOST_PICTURE).ok()?;
    if is_pixels(&bytes) {
        return Some(Drawn::Pixels(bytes));
    }
    if bytes.len() as u64 > MOST_DRAWING {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    DRAWING.is_match(&text).then(|| drawn(text.into_owned(), path.to_owned())).flatten()
}

/// None if there's more in it than anybody would draw.
fn drawn(text: String, from: String) -> Option<Drawn> {
    let page = Page::read(&text);
    let whole = page.named("svg").next()?;
    let has_width = page.attribute(whole, "width").is_some_and(|it| !it.trim().ends_with('%'));
    (page.unfolded() <= MOST_PARTS).then_some(Drawn::Drawing { text, from, has_width })
}

struct Entries<'a> {
    page: &'a Page,
    /// The file that they're in.
    from: &'a str,
    chapters: &'a HashMap<String, usize>,
    count: usize,
}

impl Entries<'_> {
    fn is_full(&mut self, depth: usize) -> bool {
        self.count += 1;
        self.count > MOST_ENTRIES || depth > DEEPEST_ENTRY
    }

    fn child(&self, of: At, names: &[&str]) -> Option<At> {
        self.page.elements(of).find(|at| names.contains(&self.page.name(*at)))
    }

    fn entry(&self, label: String, link: Option<&str>, under: Vec<Entry>) -> Entry {
        let link = link.filter(|link| !link.is_empty());
        let (path, place) = link.and_then(|link| target(self.from, link)).unwrap_or_default();
        Entry { label, chapter: self.chapters.get(&path).copied(), place, under }
    }

    fn list(&mut self, list: At, depth: usize) -> Vec<Entry> {
        let mut all = Vec::new();
        for item in self.page.elements(list).filter(|at| self.page.name(*at) == "li") {
            if self.is_full(depth) {
                break;
            }
            let name = self.child(item, &["a", "span"]);
            let under = self.child(item, &["ol"]);
            let under = under.map(|under| self.list(under, depth + 1)).unwrap_or_default();
            let link = name.and_then(|name| self.page.attribute(name, "href"));
            let label = name.map(|name| label(self.page, name)).unwrap_or_default();
            all.push(self.entry(label, link, under));
        }
        all
    }

    fn points(&mut self, around: At, depth: usize) -> Vec<Entry> {
        let mut all = Vec::new();
        for point in self.page.elements(around).filter(|at| self.page.name(*at) == "navPoint") {
            if self.is_full(depth) {
                break;
            }
            let name = self.child(point, &["navLabel"]);
            let content = self.child(point, &["content"]);
            let under = self.points(point, depth + 1);
            let link = content.and_then(|content| self.page.attribute(content, "src"));
            let label = name.map(|name| label(self.page, name)).unwrap_or_default();
            all.push(self.entry(label, link, under));
        }
        all
    }
}

/// The links of a page's pictures: first those of HTML's own, then a drawing's.
fn pictures(page: &str) -> Vec<String> {
    let page = Page::read(page);
    let all = page.named("img").chain(page.named("image"));
    all.filter_map(|at| page.link(at)).filter(|link| !link.is_empty()).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use data_encoding::BASE64;
    use serde_json::Value;

    use super::*;

    /// Made by vectors/books.mjs: what today's app makes of these.
    fn recorded() -> Value {
        serde_json::from_str(include_str!("../../../vectors/data/books.json")).unwrap()
    }

    fn bytes(of: &Value) -> Vec<u8> {
        BASE64.decode(of.as_str().unwrap().as_bytes()).unwrap()
    }

    #[test]
    fn covers_are_found_where_todays_app_finds_them() {
        let recorded = recorded();
        let books = recorded["books"].as_array().unwrap();
        assert!(books.len() > 25);
        for book in books {
            let found = Book::open(Cursor::new(bytes(&book["file"])));
            let is_open = found.is_ok();
            assert_eq!(is_open, book["opens"], "{}", book["name"]);
            let cover = found.ok().and_then(|mut book| book.cover_path());
            assert_eq!(cover.as_deref(), book["cover"].as_str(), "{}", book["name"]);
        }
    }

    fn entries(of: &[Entry]) -> Value {
        let entry = |it: &Entry| {
            let chapter = it.chapter.map_or(-1, |at| i64::try_from(at).unwrap());
            serde_json::json!([it.label, chapter, it.place, entries(&it.under)])
        };
        of.iter().map(entry).collect()
    }

    #[test]
    fn what_a_book_says_of_itself_is_the_same_as_in_todays_app() {
        let recorded = recorded();
        let books = recorded["books"].as_array().unwrap().iter();
        let mut count = 0;
        for book in books.filter(|book| !book["read"].is_null()) {
            let mut opened = Book::open(Cursor::new(bytes(&book["file"]))).unwrap();
            let read = &book["read"];
            assert_eq!(opened.title(), read["title"].as_str(), "{}", book["name"]);
            assert_eq!(opened.author(), read["author"].as_str(), "{}", book["name"]);
            assert_eq!(opened.chapters(), read["chapters"], "{}", book["name"]);
            assert_eq!(entries(&opened.contents()), read["contents"], "{}", book["name"]);
            count += 1;
        }
        assert!(count > 25);
    }

    /// The same text, links and pictures, as far as they're shown.
    #[test]
    fn chapters_are_what_todays_app_shows() {
        let recorded = recorded();
        for case in recorded["chapters"].as_array().unwrap() {
            let mut book = Book::open(Cursor::new(bytes(&recorded["chapters_book"]))).unwrap();
            let at = usize::try_from(case["at"].as_u64().unwrap()).unwrap();
            let made = book.chapter(at, 15.).unwrap();
            let (mut words, mut links, mut pictures) = (String::new(), Vec::new(), Vec::new());
            for piece in &made.flow.pieces {
                let What::Text(text) = &piece.what else { continue };
                words += &format!("{} ", text.text);
                links.extend(text.links.iter().map(|(_, link)| match link {
                    Link::Web(link) => link.clone(),
                    Link::Place(chapter, place) => format!("{chapter}:{place}"),
                }));
                pictures.extend(text.pictures.iter().map(
                    |(_, it)| match book.picture(&it.source) {
                        Some(Drawn::Pixels(_)) => "pixels",
                        Some(Drawn::Drawing { .. }) => "drawing",
                        None => "none",
                    },
                ));
            }
            let words: String = words.replace(chapter::OBJECT, "").split_whitespace().collect();
            assert_eq!(words, case["text"], "{at}");
            assert_eq!(serde_json::json!(links), case["links"], "{at}");
            // Those that aren't in the book are only what they're said to be.
            let shown = |all: &Value| {
                let all = all.as_array().unwrap().iter().filter(|it| *it != "none").cloned();
                all.collect::<Vec<_>>()
            };
            assert_eq!(shown(&serde_json::json!(pictures)), shown(&case["pictures"]), "{at}");
        }
    }

    #[test]
    fn zips_are_read_as_todays_app_does() {
        for zip in recorded()["zips"].as_array().unwrap() {
            let opened = Zip::open(Cursor::new(bytes(&zip["file"])), 10);
            let Some(files) = zip["files"].as_array() else {
                assert!(opened.is_err(), "{}", zip["name"]);
                continue;
            };
            let mut opened = opened.unwrap();
            for file in files {
                let path = file[0].as_str().unwrap();
                assert_eq!(opened.find(path), Some(path));
                let expected = (!file[1].is_null()).then(|| bytes(&file[1]));
                assert_eq!(opened.file(path, 1000).ok(), expected, "{} {path}", zip["name"]);
            }
            assert!(opened.find("not there").is_none());
        }
    }

    #[test]
    fn a_drawing_that_unfolds_without_end_is_none() {
        let uses = |n: usize| {
            format!("<g id='g{}'>{}</g>", n + 1, format!("<use href='#g{n}'/>").repeat(10))
        };
        let bomb: String = (0..9).map(uses).collect();
        let drawing =
            |inside: &str| drawn(format!("<svg><g id='g0'><b/></g>{inside}</svg>"), String::new());
        assert!(drawing(&bomb).is_none());
        assert!(drawing(&uses(0)).is_some());
        assert!(drawing("<g id='a'><use href='#a'/></g>").is_some());
    }

    #[test]
    fn paths_are_the_same_as_todays() {
        for path in recorded()["paths"].as_array().unwrap() {
            assert_eq!(plain_path(path[0].as_str().unwrap()), path[1], "{path}");
        }
        for link in recorded()["links"].as_array().unwrap() {
            let found = target(link[0].as_str().unwrap(), link[1].as_str().unwrap());
            let (path, place) = found.unzip();
            assert_eq!(path.as_deref(), link[2].as_str(), "{link}");
            assert_eq!(place.as_deref(), link[3].as_str(), "{link}");
        }
    }
}
