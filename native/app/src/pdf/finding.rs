//! Finding words in a PDF: where they are on each page that's been read so far, and which of those it's at (PDF.js's
//! `PDFFindController`).

use std::ops::Range;
use std::sync::Arc;

use voicaw_pdf::{Place, Wanted};

type Places = Vec<Range<Place>>;

/// What there is to say of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Nothing's looked for, or it isn't known yet.
    Unknown,
    Nothing,
    /// The first is 1. `count`: of the pages that were looked through so far.
    At {
        current: usize,
        count: usize,
    },
}

#[derive(Debug, PartialEq)]
enum Next {
    /// This page and which of its places.
    At(usize, usize),
    /// It has to be known what's on this page.
    After(usize),
    Nowhere,
}

/// It's on the way to the next one.
#[derive(Clone, Copy)]
struct Seeking {
    page: usize,
    /// The one it's after, or before. None: the page's own first one, or last one.
    from: Option<usize>,
    is_back: bool,
}

#[derive(Default)]
pub struct Finding {
    wanted: Option<Arc<Wanted>>,
    /// Of what's looked for: what's found of something else is no use any more.
    turn: usize,
    /// On each page. None: it hasn't been looked through.
    found: Vec<Option<Places>>,
    current: Option<(usize, usize)>,
    seeking: Option<Seeking>,
    /// Where it began: pages are looked through from there on.
    first: usize,
}

impl Finding {
    /// From this page on.
    pub fn start(&mut self, text: &str, pages: usize, page: usize) {
        self.turn += 1;
        self.wanted = Wanted::new(text).map(Arc::new);
        self.found = vec![None; if self.wanted.is_some() { pages } else { 0 }];
        self.current = None;
        self.first = page;
        self.seeking =
            self.wanted.is_some().then_some(Seeking { page, from: None, is_back: false });
    }

    pub fn wanted(&self) -> Option<(usize, Arc<Wanted>)> {
        Some((self.turn, self.wanted.clone()?))
    }

    /// Says where to go now, if that's known since.
    pub fn add(&mut self, turn: usize, all: Vec<(usize, Places)>) -> Option<(usize, Range<Place>)> {
        if turn != self.turn {
            return None;
        }
        for (page, places) in all {
            if let Some(found) = self.found.get_mut(page) {
                *found = Some(places);
            }
        }
        self.seek()
    }

    /// To the next one, or the one before.
    pub fn step(&mut self, is_back: bool) -> Option<(usize, Range<Place>)> {
        let (page, at) = self.current?;
        self.seeking = Some(Seeking { page, from: Some(at), is_back });
        self.seek()
    }

    fn seek(&mut self) -> Option<(usize, Range<Place>)> {
        match self.next(self.seeking?) {
            Next::At(page, at) => {
                self.seeking = None;
                self.current = Some((page, at));
                Some((page, self.found[page].as_ref()?[at].clone()))
            }
            Next::After(_) => None,
            Next::Nowhere => {
                self.seeking = None;
                None
            }
        }
    }

    /// Round the end, back to the page it's on.
    fn next(&self, Seeking { page, from, is_back }: Seeking) -> Next {
        let pages = self.found.len();
        for step in 0..=pages {
            let page = if is_back { page + pages - step } else { page + step } % pages;
            let Some(places) = &self.found[page] else { return Next::After(page) };
            let at = match from.filter(|_| step == 0) {
                Some(from) if is_back => from.checked_sub(1),
                Some(from) => Some(from + 1).filter(|at| *at < places.len()),
                None if is_back => places.len().checked_sub(1),
                None => (!places.is_empty()).then_some(0),
            };
            if let Some(at) = at {
                return Next::At(page, at);
            }
        }
        Next::Nowhere
    }

    /// The page that's needed most of those that weren't looked through.
    pub fn needs(&self) -> Option<usize> {
        if let Some(seeking) = self.seeking
            && let Next::After(page) = self.next(seeking)
        {
            return Some(page);
        }
        let pages = self.found.len();
        (0..pages).map(|step| (self.first + step) % pages).find(|page| self.found[*page].is_none())
    }

    /// Those of a page, each with whether it's the one that it's at.
    pub fn on(&self, page: usize) -> impl Iterator<Item = (Range<Place>, bool)> {
        let places = self.found.get(page).and_then(Option::as_ref);
        let places = places.into_iter().flatten().cloned().enumerate();
        places.map(move |(at, place)| (place, self.current == Some((page, at))))
    }

    pub fn found(&self) -> Found {
        let count = |pages: &[Option<Places>]| pages.iter().flatten().map(Vec::len).sum::<usize>();
        match self.current {
            Some((page, at)) => Found::At {
                current: count(&self.found[..page]) + at + 1,
                count: count(&self.found),
            },
            None if self.wanted.is_none() || self.found.iter().any(Option::is_none) => {
                Found::Unknown
            }
            None => Found::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(count: usize) -> Places {
        let place = |char| Place { line: 0, char };
        (0..count).map(|at| place(at)..place(at + 1)).collect()
    }

    fn at(finding: &Finding) -> (usize, usize) {
        match finding.found() {
            Found::At { current, count } => (current, count),
            _ => (0, 0),
        }
    }

    #[test]
    fn from_the_page_its_on_and_round_the_end() {
        let mut finding = Finding::default();
        assert_eq!((finding.found(), finding.needs()), (Found::Unknown, None));
        finding.start("x", 4, 2);
        assert_eq!(finding.needs(), Some(2));
        // The first one's only known once the pages before it are.
        assert_eq!(finding.add(1, vec![(3, places(1))]), None);
        assert_eq!((finding.found(), finding.needs()), (Found::Unknown, Some(2)));
        assert_eq!(finding.add(1, vec![(2, places(0))]).map(|to| to.0), Some(3));
        assert_eq!((at(&finding), finding.needs()), ((1, 1), Some(0)));
        // Round the end, once it's known what's there.
        assert_eq!(finding.step(false), None);
        assert_eq!(finding.add(1, vec![(0, places(2))]).map(|to| to.0), Some(0));
        assert_eq!(at(&finding), (1, 3));
        // Back over the page nobody looked through yet.
        assert_eq!(finding.step(true).map(|to| to.0), Some(3));
        assert_eq!((at(&finding), finding.needs()), ((3, 3), Some(1)));
        assert_eq!(finding.step(true), None);
        assert_eq!(finding.needs(), Some(1));
        assert_eq!(finding.add(1, vec![(1, places(1))]).map(|to| to.0), Some(1));
        assert_eq!((at(&finding), finding.needs()), ((3, 4), None));
        assert_eq!(finding.on(1).map(|one| one.1).collect::<Vec<_>>(), [true]);
        assert_eq!(finding.on(0).map(|one| one.1).collect::<Vec<_>>(), [false, false]);
    }

    #[test]
    fn the_only_one_is_next_to_itself_and_there_may_be_none() {
        let mut finding = Finding::default();
        finding.start("x", 1, 0);
        assert!(finding.add(1, vec![(0, places(1))]).is_some());
        assert!(finding.step(false).is_some() && finding.step(true).is_some());
        assert_eq!(at(&finding), (1, 1));
        finding.start("y", 2, 1);
        // What was found of the one before.
        assert_eq!(finding.add(1, vec![(1, places(1))]), None);
        assert_eq!(finding.add(2, vec![(0, places(0)), (1, places(0))]), None);
        assert_eq!((finding.found(), finding.needs()), (Found::Nothing, None));
        finding.start(" ", 2, 1);
        assert_eq!((finding.found(), finding.needs()), (Found::Unknown, None));
    }
}
