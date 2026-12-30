//! Reading a file while it downloads, encrypted or not: what's asked for, and little more.

use std::io::{self, Read, Seek, SeekFrom};
use std::ops::RangeInclusive;

use super::{Error, Opener, PIECE};

/// Where the encrypted file comes from.
pub trait Fetch {
    /// Exactly these bytes of it. It waits for them, so not on the window's thread.
    fn fetch(&mut self, bytes: RangeInclusive<u64>) -> io::Result<Vec<u8>>;

    /// These are likely next: it can begin with them, but doesn't wait.
    fn soon(&mut self, _: RangeInclusive<u64>) {}

    /// These parts of the file, from 0 to 1, aren't asked for as things are.
    fn kept(&mut self, _: Vec<(f32, f32)>) {}
}

impl<F: FnMut(RangeInclusive<u64>) -> io::Result<Vec<u8>>> Fetch for F {
    fn fetch(&mut self, bytes: RangeInclusive<u64>) -> io::Result<Vec<u8>> {
        self(bytes)
    }
}

/// Pieces asked for at once: few at first and after a jump, for a quick start, then twice as many each
/// time up to 2 MiB.
const FIRST: u64 = 2;
const MOST: u64 = 8;
/// Pieces kept, 6 MiB: players go back a little, and to the start after the index at the end.
pub(super) const KEPT: usize = 24;

enum Sort {
    Sealed(Box<Opener>),
    /// So many bytes.
    Plain(u64),
}

impl Sort {
    fn size(&self) -> u64 {
        match self {
            Self::Sealed(opener) => opener.size(),
            Self::Plain(size) => *size,
        }
    }

    fn pieces(&self) -> u64 {
        match self {
            Self::Sealed(opener) => opener.pieces(),
            Self::Plain(size) => size.div_ceil(PIECE),
        }
    }

    fn stored(&self, pieces: &RangeInclusive<u64>) -> RangeInclusive<u64> {
        match self {
            Self::Sealed(opener) => opener.stored(pieces),
            Self::Plain(size) => {
                pieces.start() * PIECE..=((pieces.end() + 1) * PIECE).min(*size) - 1
            }
        }
    }

    fn stored_length(&self, piece: u64) -> u64 {
        match self {
            Self::Sealed(opener) => opener.stored_length(piece),
            Self::Plain(size) => (size - piece * PIECE).min(PIECE),
        }
    }

    fn open(&self, piece: u64, stored: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Sealed(opener) => opener.open(piece, stored),
            Self::Plain(_) => Ok(()),
        }
    }
}

/// The file as if it were all here. An error of kind `InvalidData` holding an [`Error`] means the file's
/// damaged; any other is `Fetch`'s own, and reading can be tried again.
pub struct Reader<F> {
    sort: Sort,
    fetch: F,
    at: u64,
    /// The latest used last.
    pub(super) kept: Vec<(u64, Vec<u8>)>,
    /// How many to ask for next, if it's for the piece after the last ones.
    batch: u64,
    expected: u64,
}

impl<F: Fetch> Reader<F> {
    pub fn new(opener: Opener, fetch: F) -> Self {
        Self::of(Sort::Sealed(Box::new(opener)), fetch)
    }

    /// One that isn't encrypted. `first`: how it begins, which is here already.
    pub fn plain(size: u64, first: &[u8], fetch: F) -> Self {
        let mut this = Self::of(Sort::Plain(size), fetch);
        for (piece, bytes) in (0..).zip(first.chunks(PIECE as usize)) {
            if bytes.len() as u64 == this.sort.stored_length(piece) {
                this.kept.push((piece, bytes.to_vec()));
                this.expected = piece + 1;
            }
        }
        this.fetch.kept(this.parts());
        this
    }

    fn of(sort: Sort, fetch: F) -> Self {
        Self { sort, fetch, at: 0, kept: Vec::with_capacity(KEPT), batch: FIRST, expected: 0 }
    }

    pub fn size(&self) -> u64 {
        self.sort.size()
    }

    /// Where in `kept` it is.
    fn place(&self, piece: u64) -> Option<usize> {
        self.kept.iter().position(|(kept, _)| *kept == piece)
    }

    /// Downloads this piece and some after it, up to one that's already here. Where in `kept` it is then.
    fn load(&mut self, piece: u64) -> io::Result<usize> {
        let goes_on = piece == self.expected && piece > 0;
        if !goes_on {
            self.batch = FIRST;
        }
        let end = self.end_from(piece);
        let range = self.sort.stored(&(piece..=end - 1));
        let wanted = range.end() - range.start() + 1;
        let mut stored = self.fetch.fetch(range)?;
        let damaged = |error| io::Error::new(io::ErrorKind::InvalidData, error);
        if stored.len() as u64 != wanted {
            return Err(damaged(Error::Damaged));
        }
        // All of them checked before any is kept, taken from the end so that none is moved twice.
        let mut opened = Vec::with_capacity((end - piece) as usize);
        for piece in (piece..end).rev() {
            let length = self.sort.stored_length(piece) as usize;
            let mut bytes = stored.split_off(stored.len() - length);
            self.sort.open(piece, &mut bytes).map_err(damaged)?;
            opened.push((piece, bytes));
        }
        self.kept.drain(..(self.kept.len() + opened.len()).saturating_sub(KEPT));
        let place = self.kept.len();
        self.kept.extend(opened.into_iter().rev());
        self.fetch.kept(self.parts());
        self.batch = (self.batch * 2).min(MOST);
        self.expected = end;
        // Played, not looked at here and there.
        if goes_on && end < self.sort.pieces() && self.place(end).is_none() {
            let next = self.sort.stored(&(end..=self.end_from(end) - 1));
            self.fetch.soon(next);
        }
        Ok(place)
    }

    /// What's kept, with what's side by side as one.
    fn parts(&self) -> Vec<(f32, f32)> {
        let mut kept: Vec<u64> = self.kept.iter().map(|(piece, _)| *piece).collect();
        kept.sort_unstable();
        let all = self.sort.pieces().max(1) as f32;
        kept.chunk_by(|one, next| one + 1 == *next)
            .map(|side_by_side| {
                let from = side_by_side[0];
                (from as f32 / all, (from + side_by_side.len() as u64) as f32 / all)
            })
            .collect()
    }

    /// Where the pieces end that are asked for together with this one.
    fn end_from(&self, piece: u64) -> u64 {
        let end = (piece + self.batch).min(self.sort.pieces());
        (piece + 1..end).find(|next| self.place(*next).is_some()).unwrap_or(end)
    }
}

impl<F: Fetch> Read for Reader<F> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.size() || into.is_empty() {
            return Ok(0);
        }
        let piece = self.at / PIECE;
        let place = match self.place(piece) {
            Some(place) => place,
            None => self.load(piece)?,
        };
        // The one that's been unused longest is the first to go.
        self.kept[place..].rotate_left(1);
        let bytes = &self.kept[self.kept.len() - 1].1[(self.at % PIECE) as usize..];
        let length = bytes.len().min(into.len());
        into[..length].copy_from_slice(&bytes[..length]);
        self.at += length as u64;
        Ok(length)
    }
}

impl<F> Seek for Reader<F> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(to) => Some(to),
            SeekFrom::End(by) => self.sort.size().checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}
