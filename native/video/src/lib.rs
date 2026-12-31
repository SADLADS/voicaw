//! Videos and sounds, decoded by `voicaw-decoder` (FFmpeg) in a process of its own: `voicaw_helper` says
//! why. The file stays here: the decoder asks for the parts it needs, so a video plays while it downloads,
//! and only what's played is downloaded.

mod drawing;
mod player;
mod stretch;
pub mod talk;

use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub use drawing::{Drawing, Frame};
pub use player::{Failed, Fill, Player, Speakers, Status};
use serde::{Deserialize, Serialize};
use talk::{Answer, Bytes, Open, Request};
use voicaw_helper::Helper;
pub use voicaw_helper::Stopper;

/// Samples a second, always.
pub const RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    /// The biggest of the same shape in this, no bigger than itself.
    pub fn within(self, most: Self) -> Self {
        let (width, height) = (u64::from(self.width.max(1)), u64::from(self.height.max(1)));
        let (most_wide, most_high) = (u64::from(most.width), u64::from(most.height));
        if width <= most_wide && height <= most_high {
            return self;
        }
        let fit = if most_wide * height <= most_high * width {
            (most_wide, most_wide * height / width)
        } else {
            (most_high * width / height, most_high)
        };
        // Never more than it was, so it fits.
        Self { width: fit.0.max(1) as u32, height: fit.1.max(1) as u32 }
    }
}

/// What a file is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct About {
    /// None for a sound (or a kind of video we can't decode, with a sound we can). The way up it's to be
    /// shown.
    pub picture: Option<Size>,
    pub sound: bool,
    /// Not every file says.
    pub length: Option<Duration>,
}

/// A video that comes as many files, one after the other (HLS). Each begins with a whole picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pieces {
    /// When each begins, the first at 0.
    pub starts: Vec<Duration>,
    pub length: Duration,
}

impl Pieces {
    /// What a place in all of them has above its place in one: which one.
    const WHICH: u32 = 40;

    pub fn place(piece: usize, at: u64) -> u64 {
        (piece as u64) << Self::WHICH | at
    }

    /// Which piece a place is in, and where.
    pub fn piece(place: u64) -> (usize, u64) {
        ((place >> Self::WHICH) as usize, place & ((1 << Self::WHICH) - 1))
    }

    /// The one that has this time.
    pub fn at(&self, time: Duration) -> usize {
        self.starts.partition_point(|start| *start <= time).saturating_sub(1)
    }
}

/// The files of [`Pieces`], each fetched whole, as [`Video::open_pieces`] reads them.
pub struct Files<Fetch> {
    fetch: Fetch,
    /// The one that's read.
    held: Option<(usize, Arc<Vec<u8>>)>,
    place: u64,
}

impl<Fetch: FnMut(usize) -> io::Result<Arc<Vec<u8>>>> Files<Fetch> {
    pub fn new(fetch: Fetch) -> Self {
        Self { fetch, held: None, place: 0 }
    }
}

impl<Fetch: FnMut(usize) -> io::Result<Arc<Vec<u8>>>> Read for Files<Fetch> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let (piece, at) = Pieces::piece(self.place);
        let file = match self.held.take() {
            Some((held, file)) if held == piece => file,
            _ => (self.fetch)(piece)?,
        };
        let from = usize::try_from(at).unwrap_or(usize::MAX).min(file.len());
        let read = (&file[from..]).read(into)?;
        self.held = Some((piece, file));
        self.place += read as u64;
        Ok(read)
    }
}

impl<Fetch> Seek for Files<Fetch> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let SeekFrom::Start(to) = to else { return Err(io::ErrorKind::Unsupported.into()) };
        self.place = to;
        Ok(to)
    }
}

#[derive(Debug, PartialEq)]
pub struct Picture {
    pub at: Duration,
    pub size: Size,
    /// Rows from the top, each pixel blue, green, red and 255.
    pub pixels: Vec<u8>,
}

#[derive(Debug, PartialEq)]
pub struct Sound {
    pub at: Duration,
    /// Left and right, [`RATE`] a second.
    pub samples: Vec<[f32; 2]>,
}

#[derive(Debug)]
pub enum Error {
    /// Not a video or sound we know, or damaged.
    Unreadable,
    /// The file couldn't be read, as when a download fails. It can be opened again.
    File(io::Error),
    /// The decoder ended: it took too long or too much memory, broke, or isn't there.
    Stopped(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable => f.write_str("not a video or sound that can be played"),
            Self::File(error) => write!(f, "reading the file: {error}"),
            Self::Stopped(error) => write!(f, "decoding stopped: {error}"),
        }
    }
}

impl std::error::Error for Error {}

/// An open video or sound. Everything here waits for the decoder, and maybe the download, so not on the
/// window's thread. After an error it's over.
pub struct Video<File> {
    helper: Helper,
    file: File,
    about: About,
}

impl<File: Read + Seek> Video<File> {
    /// `decoder`: where `voicaw-decoder` is.
    pub fn open(decoder: &Path, mut file: File, graphics_card: bool) -> Result<Self, Error> {
        let size = file.seek(SeekFrom::End(0)).map_err(Error::File)?;
        Self::ask_for(decoder, file, &Open::Video { size, graphics_card })
    }

    /// `file` is read at the places that [`Pieces::place`] gives, and has nothing more at the end of each piece. Nothing
    /// from before the piece that has the time `from` is asked for until somebody goes there.
    pub fn open_pieces(
        decoder: &Path,
        file: File,
        pieces: Pieces,
        from: Duration,
        graphics_card: bool,
    ) -> Result<Self, Error> {
        Self::ask_for(decoder, file, &Open::Pieces { pieces, from, graphics_card })
    }

    fn ask_for(decoder: &Path, mut file: File, open: &Open) -> Result<Self, Error> {
        let mut helper = Helper::start(decoder.as_os_str(), &[]).map_err(Error::Stopped)?;
        helper.say(open, &[]).map_err(Error::Stopped)?;
        match answer(&mut helper, &mut file)? {
            (Answer::Opened(about), _) => Ok(Self { helper, file, about }),
            (Answer::Unreadable, _) => Err(Error::Unreadable),
            _ => Err(out_of_turn()),
        }
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    /// The next one, or None after the last. Whoever can't keep up asks for those `from` some time: a few
    /// from before it are left out, which saves making them.
    pub fn picture(&mut self, from: Duration) -> Result<Option<Picture>, Error> {
        match self.ask(&Request::Picture { from })? {
            (Answer::Picture { at, size }, pixels) => {
                let length = u64::from(size.width) * u64::from(size.height) * 4;
                if pixels.len() as u64 != length {
                    return Err(out_of_turn());
                }
                Ok(Some(Picture { at, size, pixels }))
            }
            (Answer::End, _) => Ok(None),
            _ => Err(out_of_turn()),
        }
    }

    /// The next of it, however far the pictures are, or None after the last.
    pub fn sound(&mut self) -> Result<Option<Sound>, Error> {
        match self.ask(&Request::Sound)? {
            (Answer::Sound { at }, samples) => {
                let numbers = samples.as_chunks::<8>().0.iter();
                let samples = numbers.map(|[a, b, c, d, e, f, g, h]| {
                    [f32::from_le_bytes([*a, *b, *c, *d]), f32::from_le_bytes([*e, *f, *g, *h])]
                });
                Ok(Some(Sound { at, samples: samples.collect() }))
            }
            (Answer::End, _) => Ok(None),
            _ => Err(out_of_turn()),
        }
    }

    /// Then the first picture is the one shown at this time, and the sound starts there.
    pub fn seek(&mut self, to: Duration) -> Result<(), Error> {
        self.say(&Request::Seek(to))
    }

    /// Pictures are made as big as they're shown, which is far less work than drawing them all of a big
    /// video's size: at most this big, from the next one on.
    pub fn fit(&mut self, most: Size) -> Result<(), Error> {
        self.say(&Request::Fit(most))
    }

    /// What's waiting for it then gets [`Error::Stopped`].
    pub fn stopper(&self) -> Stopper {
        self.helper.stopper()
    }

    pub fn process(&self) -> u32 {
        self.helper.id()
    }

    fn ask(&mut self, request: &Request) -> Result<(Answer, Vec<u8>), Error> {
        self.say(request)?;
        answer(&mut self.helper, &mut self.file)
    }

    fn say(&mut self, request: &Request) -> Result<(), Error> {
        self.helper.say(request, &[]).map_err(Error::Stopped)
    }
}

fn out_of_turn() -> Error {
    Error::Stopped(io::ErrorKind::InvalidData.into())
}

/// Hands over the parts of the file it needs, until it has an answer.
fn answer(helper: &mut Helper, file: &mut (impl Read + Seek)) -> Result<(Answer, Vec<u8>), Error> {
    loop {
        let (answer, bytes) = helper.hear().map_err(Error::Stopped)?;
        let Answer::Need { at, length } = answer else { return Ok((answer, bytes)) };
        let mut part = Vec::new();
        let read = file
            .seek(SeekFrom::Start(at))
            .and_then(|_| file.by_ref().take(length.into()).read_to_end(&mut part));
        let said = if read.is_ok() { Bytes::Here } else { Bytes::Missing };
        helper.say(&said, &part).map_err(Error::Stopped)?;
        // Said first, so that it isn't left waiting, though it's over for both.
        read.map_err(Error::File)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_time_is_in_a_piece() {
        let second = Duration::from_secs;
        let pieces = Pieces { starts: vec![second(0), second(6), second(12)], length: second(15) };
        let found = [0, 5, 6, 11, 14, 99].map(|time| pieces.at(second(time)));
        assert_eq!(found, [0, 0, 1, 1, 2, 2]);
        assert_eq!(Pieces::piece(Pieces::place(7, 12_345)), (7, 12_345));
        assert_eq!(Pieces { starts: Vec::new(), length: second(0) }.at(second(1)), 0);
    }

    #[test]
    fn fits_without_changing_shape() {
        let size = |width, height| Size { width, height };
        assert_eq!(size(3840, 2160).within(size(1000, 1000)), size(1000, 562));
        assert_eq!(size(1080, 1920).within(size(1000, 500)), size(281, 500));
        assert_eq!(size(320, 240).within(size(1000, 1000)), size(320, 240));
        assert_eq!(size(10_000, 1).within(size(100, 100)), size(100, 1));
        assert_eq!(size(u32::MAX, u32::MAX).within(size(7, 7)), size(7, 7));
    }
}
