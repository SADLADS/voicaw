//! Where each document was left, for it to open there again (`utils/pdfPosition.js`, `utils/epubPosition.js`): on this device only, and forgotten
//! when they log out.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::account::Session;
use crate::device::{Device, Small, Trouble};
use crate::server::Place;

const PURPOSE: &str = "voicaw/device-reading/v1";
/// Those read longest ago are forgotten first.
const MOST: usize = 1000;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mark {
    /// The page at the top, from 0, and how much of it is above that, from 0 to 1.
    Pdf { page: usize, down: f64 },
    /// The chapter, from 0, and how far down it, of all there is to scroll.
    Book { chapter: usize, down: f64 },
}

/// The last one read is the last.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Marks(Vec<(String, Mark)>);

impl Marks {
    fn leave(&mut self, document: &str, mark: Mark) {
        self.0.retain(|(name, _)| name != document);
        self.0.push((document.to_owned(), mark));
        let over = self.0.len().saturating_sub(MOST);
        self.0.drain(..over);
    }

    fn find(&self, document: &str) -> Option<Mark> {
        self.0.iter().find(|(name, _)| name == document).map(|(_, mark)| *mark)
    }
}

/// What a file's known by here: what the server stores it as, the end of its address (`utils/readerPosition.js`).
pub fn name_of(address: &str) -> Option<&str> {
    let path = address.split(['#', '?']).next()?;
    path.rsplit('/').next().filter(|name| !name.is_empty())
}

pub struct Reading(Small<Marks>);

impl Reading {
    /// Waits for the disk. What can't be read is as if nothing had been.
    pub fn open(device: &Arc<Device>, place: &Place, session: &Session) -> Self {
        Self(Small::open(device, ("reading", PURPOSE), place, session))
    }

    pub fn find(&self, document: &str) -> Option<Mark> {
        self.0.now().find(document)
    }

    /// To be kept by [`Self::keep`].
    pub fn leave(&self, document: &str, mark: Mark) {
        self.0.now().leave(document, mark);
    }

    /// Waits for the disk.
    pub fn keep(&self) -> Result<(), Trouble> {
        self.0.keep()
    }

    /// They've logged out. Waits for the disk.
    pub fn end(&self) -> Result<(), Trouble> {
        self.0.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_found_where_it_was_left() {
        let mut marks = Marks::default();
        let mark = |page| Mark::Pdf { page, down: 0.5 };
        marks.leave("a.bin", mark(1));
        marks.leave("b.bin", mark(2));
        marks.leave("a.bin", mark(3));
        assert_eq!(marks.find("a.bin"), Some(mark(3)));
        assert_eq!(marks.find("b.bin"), Some(mark(2)));
        assert_eq!(marks.find("c.bin"), None);
        (0..MOST - 1).for_each(|n| marks.leave(&n.to_string(), mark(n)));
        assert_eq!((marks.find("a.bin"), marks.find("b.bin")), (Some(mark(3)), None));
    }

    /// As `client/src/utils/readerPosition.js`.
    #[test]
    fn a_file_is_known_by_what_its_stored_as() {
        assert_eq!(name_of("https://x/files/a-b.bin?x=/1#v=2&k=/3"), Some("a-b.bin"));
        assert_eq!(name_of("https://x/"), None);
        assert_eq!(name_of(""), None);
    }
}
