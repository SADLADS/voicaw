//! Books (EPUB): a `.zip` with a file in it that says what the others are (`client/src/services/epub/epubPackage.js`).
//! Anybody can have made one, so nothing in it is believed: not how large it is, nor what kind.

mod zip;

use std::io::{self, ErrorKind, Read, Seek};
use std::sync::LazyLock;

use regex::Regex;
use roxmltree::{Document, Node, ParsingOptions};

pub use zip::{Zip, plain_path};

const MOST_FILES: u64 = 20_000;
const MOST_CHAPTERS: usize = 5_000;
/// Of a file that says what's in the book.
const MOST_TEXT: u64 = 5 * 1024 * 1024;
const MOST_COVER: u64 = 20 * 1024 * 1024;
const LINKS: &str = "http://www.w3.org/1999/xlink";

struct Item {
    id: String,
    path: String,
    is_cover: bool,
}

pub struct Book<File> {
    zip: Zip<File>,
    /// Of `items`: those that are read, in order.
    chapters: Vec<usize>,
    items: Vec<Item>,
    cover: Option<usize>,
}

fn broken() -> io::Error {
    ErrorKind::InvalidData.into()
}

/// None if it isn't quite right. Nothing it names is ever fetched.
fn xml(text: &str) -> Option<Document<'_>> {
    let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    Document::parse_with_options(text, options).ok()
}

/// Whatever they call where such names are from.
fn named<'a, 'b>(document: &'a Document<'b>, name: &'a str) -> impl Iterator<Item = Node<'a, 'b>> {
    document.descendants().filter(move |node| node.is_element() && node.tag_name().name() == name)
}

/// Where a link in a file of the book's leads, in the book. None if that's another site.
fn target(from: &str, link: &str) -> Option<String> {
    static SITE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?i:[a-z][a-z0-9+.-]*:|//)").expect("it's a pattern"));
    let link = link.trim();
    if SITE.is_match(link) {
        return None;
    }
    let link = link.split(['#', '?']).next().unwrap_or_default();
    if link.is_empty() {
        return Some(from.to_owned());
    }
    let folder = from.rfind('/').map_or("", |end| &from[..=end]);
    Some(plain_path(&if link.starts_with('/') {
        link.to_owned()
    } else {
        format!("{folder}{link}")
    }))
}

fn text<File: Read + Seek>(zip: &mut Zip<File>, path: &str) -> io::Result<String> {
    let text = zip.file(path, MOST_TEXT)?;
    let text = String::from_utf8_lossy(&text);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

impl<File: Read + Seek> Book<File> {
    pub fn open(file: File) -> io::Result<Self> {
        let mut zip = Zip::open(file, MOST_FILES)?;
        let container = text(&mut zip, "META-INF/container.xml")?;
        let place = xml(&container).and_then(|container| {
            let mut places =
                named(&container, "rootfile").filter_map(|it| it.attribute("full-path"));
            places.find(|place| !place.is_empty()).map(plain_path)
        });
        let place = place.ok_or_else(broken)?;
        let package = text(&mut zip, &place)?;
        let package = xml(&package).ok_or_else(broken)?;

        let mut items: Vec<Item> = Vec::new();
        for item in named(&package, "item") {
            let get = |name| item.attribute(name).filter(|it| !it.is_empty());
            let (Some(id), Some(link)) = (get("id"), get("href")) else { continue };
            let Some(path) = target(&place, link) else { continue };
            let is_cover = get("properties")
                .is_some_and(|all| all.split_whitespace().any(|one| one == "cover-image"));
            let item = Item { id: id.to_owned(), path, is_cover };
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
        Ok(Self { zip, chapters, items, cover })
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
        let page = text(&mut self.zip, &path).ok()?;
        let links = pictures(&page).into_iter().filter_map(|link| target(&path, &link));
        links.into_iter().find(|link| self.zip.find(link).is_some())
    }

    /// Its cover's file: it may be anything.
    pub fn cover(&mut self) -> Option<Vec<u8>> {
        let path = self.cover_path()?;
        self.zip.file(&path, MOST_COVER).ok()
    }
}

/// The links of a page's pictures: first those of HTML's own, then a drawing's.
fn pictures(page: &str) -> Vec<String> {
    if let Some(page) = xml(page) {
        let link = |node: Node<'_, '_>| {
            let link = node
                .attribute("src")
                .or_else(|| node.attribute((LINKS, "href")))
                .or_else(|| node.attribute("href"));
            link.filter(|link| !link.is_empty()).map(str::to_owned)
        };
        return named(&page, "img").chain(named(&page, "image")).filter_map(link).collect();
    }
    // Many pages aren't quite XML. That's enough of them to find a picture; the reader reads them properly.
    static PICTURE: LazyLock<Regex> = LazyLock::new(|| {
        let link = r#"(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#;
        let quoted = r#"(?:[^>"']|"[^"]*"|'[^']*')*?"#;
        let pattern = format!(
            r"(?is)<!--.*?-->|<ima?ge?\s(?:{quoted}\s)??(?:src|xlink:href|href)\s*=\s*{link}"
        );
        Regex::new(&pattern).expect("it's a pattern")
    });
    let found = PICTURE.captures_iter(page);
    found
        .filter_map(|it| {
            it.iter().skip(1).flatten().next().map(|link| link.as_str().replace("&amp;", "&"))
        })
        .filter(|link| !link.is_empty())
        .collect()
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
    fn paths_are_the_same_as_todays() {
        for path in recorded()["paths"].as_array().unwrap() {
            assert_eq!(plain_path(path[0].as_str().unwrap()), path[1], "{path}");
        }
        for link in recorded()["links"].as_array().unwrap() {
            let found = target(link[0].as_str().unwrap(), link[1].as_str().unwrap());
            assert_eq!(found.as_deref(), link[2].as_str(), "{link}");
        }
    }
}
