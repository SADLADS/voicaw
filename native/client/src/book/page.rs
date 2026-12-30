//! A page of a book as a tree, read as XML if it is that, or else as browsers read HTML (`parseDocument` in
//! `epubPackage.js`). It's only read: nothing it names is fetched, and nothing in it runs.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use html5ever::interface::{ElemName, ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{Attribute, LocalName, Namespace, ParseOpts, QualName, parse_document};
use roxmltree::{Document, ParsingOptions};

const LINKS: &str = "http://www.w3.org/1999/xlink";
const BOOKS: &str = "http://www.idpf.org/2007/ops";
const DRAWINGS: &str = "http://www.w3.org/2000/svg";
/// How deep something can be: Chrome puts no more than these inside each other either.
const DEEPEST: usize = 512;

/// For each tag, the parser looks through those that are open: somebody can write a page that keeps it at that for days.
/// The largest there really are take a hundredth of this; what comes after it isn't read. It's looked at after each piece.
const MOST_WORK: u64 = 100_000_000;
const PIECE: usize = 4096;

/// Its place in the page. The page itself is 0.
pub type At = usize;

pub enum Kind {
    Element {
        name: String,
        attributes: Vec<(String, String)>,
    },
    Text(String),
    /// The page itself, and what isn't shown.
    Other,
}

pub struct Node {
    pub kind: Kind,
    pub parent: Option<At>,
    pub children: Vec<At>,
}

pub struct Page(Vec<Node>);

/// None if it isn't quite right. Nothing it names is ever fetched.
pub fn xml(text: &str) -> Option<Document<'_>> {
    let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    Document::parse_with_options(text, options).ok()
}

impl Page {
    pub fn read(text: &str) -> Self {
        xml(text).map_or_else(|| Self::html(text), |document| Self::of(&document))
    }

    fn of(document: &Document<'_>) -> Self {
        let mut nodes = Vec::new();
        // What's in the tree has the same place here.
        for node in document.descendants() {
            let kind = if node.is_element() {
                let name = node.tag_name().name().to_owned();
                let attribute = |it: roxmltree::Attribute<'_, '_>| {
                    let before = match it.namespace() {
                        Some(LINKS) => "xlink:",
                        Some(BOOKS) => "epub:",
                        _ => "",
                    };
                    (format!("{before}{}", it.name()), it.value().to_owned())
                };
                Kind::Element { name, attributes: node.attributes().map(attribute).collect() }
            } else {
                node.text()
                    .filter(|_| node.is_text())
                    .map_or(Kind::Other, |it| Kind::Text(it.into()))
            };
            let parent = node.parent().map(|parent| parent.id().get_usize());
            nodes.push(Node { kind, parent, children: Vec::new() });
            if let Some(parent) = parent {
                let at = nodes.len() - 1;
                nodes[parent].children.push(at);
            }
        }
        Self(nodes)
    }

    fn html(text: &str) -> Self {
        let mut parser = parse_document(Growing::default(), ParseOpts::default());
        let mut left = text;
        while !left.is_empty() && parser.tokenizer.sink.sink.looked.get() < MOST_WORK {
            let (now, later) = left.split_at(left.ceil_char_boundary(PIECE.min(left.len())));
            parser.process(now.into());
            left = later;
        }
        parser.finish()
    }

    pub fn node(&self, at: At) -> &Node {
        &self.0[at]
    }

    /// Of an element. Empty for all else.
    pub fn name(&self, at: At) -> &str {
        if let Kind::Element { name, .. } = &self.0[at].kind { name } else { "" }
    }

    pub fn attribute(&self, at: At, wanted: &str) -> Option<&str> {
        let Kind::Element { attributes, .. } = &self.0[at].kind else { return None };
        attributes.iter().find(|(name, _)| name == wanted).map(|(_, value)| value.as_str())
    }

    /// The elements in one, as they stand.
    pub fn elements(&self, at: At) -> impl DoubleEndedIterator<Item = At> {
        let children = self.0[at].children.iter().copied();
        children.filter(|at| matches!(self.0[*at].kind, Kind::Element { .. }))
    }

    /// Everything in one with where that starts, itself first, but nothing deeper than makes sense.
    pub fn inside(&self, at: At) -> impl Iterator<Item = At> {
        let mut open = vec![(at, 0)];
        std::iter::from_fn(move || {
            let (at, depth) = open.pop()?;
            if depth < DEEPEST {
                open.extend(self.0[at].children.iter().rev().map(|child| (*child, depth + 1)));
            }
            Some(at)
        })
    }

    pub fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = At> {
        self.inside(0).filter(move |at| self.name(*at) == name)
    }

    /// All the text in one.
    pub fn text(&self, at: At) -> String {
        let text = |at: At| match &self.0[at].kind {
            Kind::Text(text) => Some(text.as_str()),
            _ => None,
        };
        self.inside(at).filter_map(text).collect()
    }

    /// Where a picture's link leads: `src` of HTML's own, or a drawing's.
    pub fn link(&self, at: At) -> Option<&str> {
        ["src", "xlink:href", "href"].iter().find_map(|name| self.attribute(at, name))
    }

    /// How many elements a drawing has once each `use` is what it's of. A few that use each other can be more than there's
    /// room for anywhere.
    pub fn unfolded(&self) -> u64 {
        let ids = self.inside(0).filter_map(|at| Some((self.attribute(at, "id")?, at)));
        let ids: HashMap<_, _> = ids.collect();
        self.unfolded_in(0, 0, &ids, &mut HashMap::new())
    }

    fn unfolded_in(
        &self,
        at: At,
        depth: usize,
        ids: &HashMap<&str, At>,
        known: &mut HashMap<At, u64>,
    ) -> u64 {
        if let Some(count) = known.get(&at) {
            return *count;
        }
        if depth > DEEPEST {
            return u64::MAX;
        }
        // One that's in itself isn't drawn.
        known.insert(at, 0);
        let link = self.link(at).filter(|_| self.name(at) == "use");
        let used = link.and_then(|link| ids.get(link.trim().strip_prefix('#')?)).copied();
        let inside = self.elements(at).chain(used);
        let count = inside
            .map(|one| self.unfolded_in(one, depth + 1, ids, known))
            .fold(1, u64::saturating_add);
        known.insert(at, count);
        count
    }

    /// A drawing in the page, as a file of its own.
    pub fn drawing(&self, at: At) -> String {
        let mut out = String::new();
        self.write(at, 0, &mut out);
        out
    }

    fn write(&self, at: At, depth: usize, out: &mut String) {
        let escaped = |text: &str| {
            let text = text.replace('&', "&amp;").replace('<', "&lt;");
            text.replace('>', "&gt;").replace('"', "&quot;")
        };
        match &self.0[at].kind {
            Kind::Text(text) => out.push_str(&escaped(text)),
            Kind::Other => {}
            Kind::Element { name, attributes } => {
                out.push_str(&format!("<{name}"));
                if depth == 0 {
                    out.push_str(&format!(" xmlns=\"{DRAWINGS}\" xmlns:xlink=\"{LINKS}\""));
                }
                let known = |name: &str| name.starts_with("xlink:") || !name.contains(':');
                for (name, value) in attributes.iter().filter(|(name, _)| known(name)) {
                    if name != "xmlns" && is_name(name) {
                        out.push_str(&format!(" {name}=\"{}\"", escaped(value)));
                    }
                }
                out.push('>');
                if depth < DEEPEST {
                    self.0[at].children.iter().for_each(|child| self.write(*child, depth + 1, out));
                }
                out.push_str(&format!("</{name}>"));
            }
        }
    }
}

/// HTML allows more in them than XML.
fn is_name(name: &str) -> bool {
    let is_in = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':');
    name.chars().all(is_in) && name.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

/// What the HTML parser puts together.
struct Growing {
    nodes: RefCell<Vec<Node>>,
    /// Of the elements, by where they are. Empty for all else.
    names: RefCell<Vec<Option<QualName>>>,
    /// How often it was asked for one of them.
    looked: Cell<u64>,
}

impl Default for Growing {
    fn default() -> Self {
        let page = Node { kind: Kind::Other, parent: None, children: Vec::new() };
        Self {
            nodes: RefCell::new(vec![page]),
            names: RefCell::new(vec![None]),
            looked: Cell::new(0),
        }
    }
}

impl Growing {
    fn add(&self, kind: Kind, name: Option<QualName>) -> At {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(Node { kind, parent: None, children: Vec::new() });
        self.names.borrow_mut().push(name);
        nodes.len() - 1
    }

    fn take_out(&self, at: At) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(parent) = nodes[at].parent.take() {
            let children = &mut nodes[parent].children;
            // It's nearly always the last.
            if let Some(found) = children.iter().rposition(|child| *child == at) {
                children.remove(found);
            }
        }
    }

    /// `before`: which of its children it comes before. None: after all.
    fn put(&self, parent: At, before: Option<usize>, new: NodeOrText<At>) {
        let new = match new {
            NodeOrText::AppendNode(new) => {
                self.take_out(new);
                new
            }
            NodeOrText::AppendText(text) => {
                let mut nodes = self.nodes.borrow_mut();
                let place = before.unwrap_or(nodes[parent].children.len());
                let last = place.checked_sub(1).map(|last| nodes[parent].children[last]);
                if let Some(Kind::Text(there)) = last.map(|last| &mut nodes[last].kind) {
                    there.push_str(&text);
                    return;
                }
                drop(nodes);
                self.add(Kind::Text(text.into()), None)
            }
        };
        let mut nodes = self.nodes.borrow_mut();
        nodes[new].parent = Some(parent);
        let children = &mut nodes[parent].children;
        let place = before.unwrap_or(children.len()).min(children.len());
        children.insert(place, new);
    }
}

fn plain(attributes: Vec<Attribute>) -> impl Iterator<Item = (String, String)> {
    attributes.into_iter().map(|it| {
        let name = match &it.name.prefix {
            Some(prefix) if !prefix.is_empty() => format!("{prefix}:{}", it.name.local),
            _ => it.name.local.to_string(),
        };
        (name, it.value.into())
    })
}

#[derive(Debug)]
struct Named(QualName);

impl ElemName for Named {
    fn ns(&self) -> &Namespace {
        &self.0.ns
    }

    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}

impl TreeSink for Growing {
    type Handle = At;
    type Output = Page;
    type ElemName<'a> = Named;

    fn finish(self) -> Page {
        Page(self.nodes.into_inner())
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> At {
        0
    }

    fn elem_name(&self, target: &At) -> Named {
        self.looked.set(self.looked.get() + 1);
        let name = self.names.borrow()[*target].clone();
        Named(name.expect("only elements are asked for their names"))
    }

    fn create_element(&self, name: QualName, attributes: Vec<Attribute>, _: ElementFlags) -> At {
        let attributes = plain(attributes).collect();
        self.add(Kind::Element { name: name.local.to_string(), attributes }, Some(name))
    }

    fn create_comment(&self, _: StrTendril) -> At {
        self.add(Kind::Other, None)
    }

    fn create_pi(&self, _: StrTendril, _: StrTendril) -> At {
        self.add(Kind::Other, None)
    }

    fn append(&self, parent: &At, child: NodeOrText<At>) {
        self.put(*parent, None, child);
    }

    fn append_based_on_parent_node(&self, element: &At, before: &At, child: NodeOrText<At>) {
        if self.nodes.borrow()[*element].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(before, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    /// What's in a template isn't shown, wherever it is.
    fn get_template_contents(&self, target: &At) -> At {
        *target
    }

    fn same_node(&self, one: &At, other: &At) -> bool {
        one == other
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &At, new: NodeOrText<At>) {
        // It may be moved from right before it.
        if let NodeOrText::AppendNode(new) = &new {
            self.take_out(*new);
        }
        let nodes = self.nodes.borrow();
        let Some(parent) = nodes[*sibling].parent else { return };
        let place = nodes[parent].children.iter().rposition(|child| child == sibling);
        drop(nodes);
        self.put(parent, place, new);
    }

    fn add_attrs_if_missing(&self, target: &At, new: Vec<Attribute>) {
        if let Kind::Element { attributes, .. } = &mut self.nodes.borrow_mut()[*target].kind {
            for (name, value) in plain(new) {
                if !attributes.iter().any(|(there, _)| *there == name) {
                    attributes.push((name, value));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &At) {
        self.take_out(*target);
    }

    fn reparent_children(&self, node: &At, new_parent: &At) {
        let mut nodes = self.nodes.borrow_mut();
        let children = std::mem::take(&mut nodes[*node].children);
        children.iter().for_each(|child| nodes[*child].parent = Some(*new_parent));
        nodes[*new_parent].children.extend(children);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_isnt_quite_xml_is_read_as_browsers_do() {
        let xml = Page::read(
            "<html xmlns:epub='http://www.idpf.org/2007/ops'><body><a id='x'/><p epub:type='z'>One</p></body></html>",
        );
        let empty = xml.named("a").next().unwrap();
        assert_eq!((xml.text(empty).as_str(), xml.text(0).as_str()), ("", "One"));
        let p = xml.named("p").next().unwrap();
        assert_eq!(xml.attribute(p, "epub:type"), Some("z"));
        let html = Page::read(
            "<body><p>One<br>two &nbsp;&amp; <p epub:type=z>Three<table>four<tr><td>five</table>",
        );
        assert_eq!(html.text(0), "Onetwo \u{a0}& Threefourfive");
        assert_eq!(html.named("p").count(), 2);
        let last = html.named("p").nth(1).unwrap();
        assert_eq!(html.attribute(last, "epub:type"), Some("z"));
        // What doesn't belong in a table is put before it.
        let table = html.named("table").next().unwrap();
        assert!(html.text(table).starts_with("five"));
        assert_eq!(html.named("tbody").count(), 1);
    }

    #[test]
    fn a_drawing_is_a_file_of_its_own() {
        for before in ["<html xmlns:xlink='http://www.w3.org/1999/xlink'>", "<br>"] {
            let page = Page::read(&format!(
                "{before}<svg viewBox='0 0 2 3'><image xlink:href='a.png?b&amp;c'/><text>1 &lt; 2</text></svg></html>"
            ));
            let drawing = page.drawing(page.named("svg").next().unwrap());
            let drawing = xml(&drawing).unwrap();
            let image = drawing.descendants().find(|it| it.has_tag_name("image")).unwrap();
            assert_eq!(image.attribute((LINKS, "href")), Some("a.png?b&c"));
            assert_eq!(drawing.root_element().attribute("viewBox"), Some("0 0 2 3"));
            assert_eq!(drawing.root_element().tag_name().namespace(), Some(DRAWINGS));
        }
    }

    #[test]
    fn however_deep_it_is_it_ends() {
        for page in ["<div>".repeat(200_000), "<b><i>".repeat(20_000)] {
            let page = Page::read(&format!("{page}x"));
            assert!(page.inside(0).count() < 200_010);
            assert!(page.drawing(0).is_empty());
            assert!(page.drawing(1).len() < 20_000);
        }
    }
}
