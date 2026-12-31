//! A file taken apart: its pictures and sound in the order they come.

use std::collections::VecDeque;
use std::io;
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::Duration;

use rsmpeg::avcodec::AVPacket;
use rsmpeg::avformat::{AVFormatContextInput, AVIOContextContainer};
use rsmpeg::ffi;
use voicaw_video::{About, Picture, Pieces, Size};

use crate::file::App;
use crate::picture::{NoGraphicsCard, Pictures};
use crate::sound::Sound;

/// In millionths of a second, from the file's start.
pub type Time = i64;

pub fn duration(time: Time) -> Duration {
    Duration::from_micros(time.max(0) as u64)
}

#[derive(Default)]
struct Waiting {
    pictures: VecDeque<AVPacket>,
    sound: VecDeque<AVPacket>,
    size: usize,
}

/// Files keep sound beside its pictures; one that doesn't isn't worth more memory than this.
const MOST_WAITING: usize = 256 << 20;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Pictures,
    Sound,
}

pub struct Source {
    file: AVFormatContextInput,
    /// If it comes in pieces, instead of as one file.
    pieces: Option<(Arc<App>, Pieces)>,
    /// When it says it starts, which needn't be 0.
    start: Time,
    /// If it says.
    length: Option<Time>,
    pictures: Option<Pictures>,
    sound: Option<Sound>,
    /// Sound that's decoded.
    ready: VecDeque<(Time, Vec<u8>)>,
    /// What was read while looking for the other, still to be decoded: that's far smaller.
    waiting: Waiting,
    /// Where to go before the next.
    wanted: Option<Duration>,
    /// All of the file's been read, and all of each decoded.
    ended: bool,
    pictures_done: bool,
    sound_done: bool,
}

/// The time of something in the file, by the clock of the part it's in.
pub fn time(at: i64, clock: ffi::AVRational) -> Option<Time> {
    let unknown = at == ffi::AV_NOPTS_VALUE || clock.num <= 0 || clock.den <= 0;
    let micros = || i128::from(at) * 1_000_000 * i128::from(clock.num) / i128::from(clock.den);
    if unknown { None } else { micros().try_into().ok() }
}

impl Source {
    /// None if there's nothing in it that we can decode.
    pub fn open(app: &Arc<App>, size: u64, graphics_card: bool) -> Option<Self> {
        let file = open(app.file(size))?;
        let (start, length) = (start(&file), length(&file));
        Self::of(file, None, (start, length), graphics_card)
    }

    pub fn open_pieces(
        app: &Arc<App>,
        pieces: Pieces,
        from: Duration,
        graphics_card: bool,
    ) -> Option<Self> {
        let (file, start) = open_piece(app, &pieces, from)?;
        let length = Some(pieces.length.as_micros().try_into().ok()?);
        let mut this = Self::of(file, Some((app.clone(), pieces)), (start, length), graphics_card)?;
        this.wanted = Some(from);
        Some(this)
    }

    fn of(
        file: AVFormatContextInput,
        pieces: Option<(Arc<App>, Pieces)>,
        (start, length): (Time, Option<Time>),
        graphics_card: bool,
    ) -> Option<Self> {
        let find = |kind| file.find_best_stream(kind).ok()?.map(|(index, _)| index);
        let stream = |index: usize| file.streams().get(index);
        // A song's cover isn't a video.
        let cover = |index: &usize| {
            stream(*index)
                .is_some_and(|it| it.disposition as u32 & ffi::AV_DISPOSITION_ATTACHED_PIC != 0)
        };
        let pictures = find(ffi::AVMEDIA_TYPE_VIDEO)
            .filter(|index| !cover(index))
            .and_then(|index| Pictures::open(index, stream(index)?, graphics_card));
        let sound =
            find(ffi::AVMEDIA_TYPE_AUDIO).and_then(|index| Sound::open(index, stream(index)?));
        if pictures.is_none() && sound.is_none() {
            return None;
        }
        Some(Self {
            file,
            pieces,
            start,
            length,
            pictures,
            sound,
            ready: VecDeque::new(),
            waiting: Waiting::default(),
            wanted: None,
            ended: false,
            pictures_done: false,
            sound_done: false,
        })
    }

    pub fn about(&self) -> About {
        About {
            picture: self.pictures.as_ref().map(Pictures::size),
            sound: self.sound.is_some(),
            length: self.length.map(duration),
        }
    }

    pub fn fit(&mut self, most: Size) {
        if let Some(pictures) = &mut self.pictures {
            pictures.fit(most);
        }
    }

    /// A picture that's been handed over.
    pub fn done_with(&mut self, pixels: Vec<u8>) {
        if let Some(pictures) = &mut self.pictures {
            pictures.done_with(pixels);
        }
    }

    pub fn picture(&mut self, from: Duration) -> io::Result<Option<Picture>> {
        self.go_where_wanted()?;
        let from = from.as_micros().try_into().unwrap_or(Time::MAX);
        while let Some(pictures) = &mut self.pictures {
            match pictures.piece(self.start, from) {
                Ok(Some(picture)) => return Ok(Some(picture)),
                Ok(None) if !self.read(Kind::Pictures)? => break,
                Ok(None) => {}
                Err(NoGraphicsCard) => self.resume()?,
            }
        }
        Ok(None)
    }

    pub fn sound(&mut self) -> io::Result<Option<(Duration, Vec<u8>)>> {
        self.go_where_wanted()?;
        loop {
            if let Some((at, samples)) = self.ready.pop_front() {
                return Ok(Some((duration(at), samples)));
            }
            if self.sound.is_none() || !self.read(Kind::Sound)? {
                return Ok(None);
            }
        }
    }

    /// Hands the next piece of this kind to what decodes it. False after the last.
    fn read(&mut self, kind: Kind) -> io::Result<bool> {
        let packet = self.packet(kind)?;
        let done = match kind {
            Kind::Pictures => &mut self.pictures_done,
            Kind::Sound => &mut self.sound_done,
        };
        if *done {
            return Ok(false);
        }
        *done = packet.is_none();
        match (kind, &mut self.pictures, &mut self.sound) {
            (Kind::Pictures, Some(pictures), _) => pictures.give(packet.as_ref()),
            (Kind::Sound, _, Some(sound)) => {
                sound.give(packet.as_ref(), self.start, &mut self.ready)
            }
            _ => {}
        }
        Ok(true)
    }

    fn packet(&mut self, kind: Kind) -> io::Result<Option<AVPacket>> {
        loop {
            let waiting = match kind {
                Kind::Pictures => &mut self.waiting.pictures,
                Kind::Sound => &mut self.waiting.sound,
            };
            if let Some(packet) = waiting.pop_front() {
                self.waiting.size -= packet.size as usize;
                return Ok(Some(packet));
            }
            if self.ended {
                return Ok(None);
            }
            let Some(packet) = self.file.read_packet().map_err(io::Error::other)? else {
                self.ended = true;
                continue;
            };
            let index = Some(packet.stream_index as usize);
            let size = packet.size as usize;
            if index == self.pictures.as_ref().map(|it| it.index) {
                self.waiting.pictures.push_back(packet);
            } else if index == self.sound.as_ref().map(|it| it.index) {
                self.waiting.sound.push_back(packet);
            } else {
                continue;
            }
            self.waiting.size += size;
            if self.waiting.size > MOST_WAITING {
                return Err(io::ErrorKind::OutOfMemory.into());
            }
        }
    }

    fn go_where_wanted(&mut self) -> io::Result<()> {
        self.wanted.take().map_or(Ok(()), |wanted| self.find(wanted))
    }

    /// What comes next is from this time.
    pub fn seek(&mut self, to: Duration) {
        self.wanted = Some(to);
    }

    /// Goes on from this time: from the last whole picture before it, leaving out what's earlier.
    fn find(&mut self, to: Duration) -> io::Result<()> {
        let to = to.as_micros().min(i64::MAX as u128 / 4) as Time;
        let to = self.length.map_or(to, |length| to.min(length));
        let (mut start, mut earlier) = (to, 1_000_000);
        loop {
            self.go(start)?;
            self.ready.clear();
            if let Some(pictures) = &mut self.pictures {
                pictures.restart(to);
            }
            if let Some(sound) = &mut self.sound {
                sound.restart(to);
            }
            match self.found()? {
                Some(false) if start > 0 => {
                    start = (start - earlier).max(0);
                    earlier *= 4;
                }
                Some(_) => return Ok(()),
                None => self.without_graphics_card()?,
            }
        }
    }

    /// Whether what's to be shown first was found. None if the graphics card can't.
    fn found(&mut self) -> io::Result<Option<bool>> {
        while let Some(pictures) = &mut self.pictures {
            match pictures.found(self.start) {
                Ok(Some(found)) => return Ok(Some(found)),
                Ok(None) if !self.read(Kind::Pictures)? => break,
                Ok(None) => {}
                Err(NoGraphicsCard) => return Ok(None),
            }
        }
        Ok(Some(true))
    }

    fn without_graphics_card(&mut self) -> io::Result<()> {
        let pictures = self.pictures.as_mut().ok_or(io::ErrorKind::InvalidData)?;
        let stream = self.file.streams().get(pictures.index);
        let changed = stream.is_some_and(|stream| pictures.without_graphics_card(stream));
        if changed { Ok(()) } else { Err(io::ErrorKind::Unsupported.into()) }
    }

    /// Goes on from here without the graphics card.
    fn resume(&mut self) -> io::Result<()> {
        self.without_graphics_card()?;
        let shown = self.pictures.as_ref().and_then(Pictures::shown).unwrap_or(0);
        let heard = self.sound.as_ref().map(Sound::next);
        self.go(heard.map_or(shown, |heard| heard.min(shown)))?;
        if let (Some(sound), Some(heard)) = (&mut self.sound, heard) {
            sound.restart(heard);
        }
        Ok(())
    }

    /// To the last place at or before this time that can be decoded from.
    fn go(&mut self, to: Time) -> io::Result<()> {
        if let Some((app, pieces)) = &self.pieces {
            let opened = open_piece(app, pieces, duration(to));
            (self.file, self.start) = opened.ok_or(io::ErrorKind::InvalidData)?;
            self.begin();
            return Ok(());
        }
        // The pictures decide where that is.
        let index = match (&self.pictures, &self.sound) {
            (Some(pictures), _) => pictures.index,
            (None, Some(sound)) => sound.index,
            (None, None) => return Ok(()),
        };
        let clock = self.file.streams().get(index).map(|stream| stream.time_base);
        let clock = clock.filter(|clock| clock.num > 0 && clock.den > 0);
        let clock = clock.ok_or(io::ErrorKind::InvalidData)?;
        let ticks = i128::from(to + self.start) * i128::from(clock.den)
            / (i128::from(clock.num) * 1_000_000);
        let ticks = ticks.try_into().unwrap_or(i64::MAX);
        let back = ffi::AVSEEK_FLAG_BACKWARD as i32;
        self.file
            .seek(index as i32, ticks, back)
            // Nothing that early: from the start.
            .or_else(|_| self.file.seek(index as i32, 0, back))
            .map_err(io::Error::other)?;
        self.begin();
        Ok(())
    }

    /// Nothing's been read yet of what comes now.
    fn begin(&mut self) {
        self.waiting = Waiting::default();
        self.ended = false;
        self.pictures_done = false;
        self.sound_done = false;
    }
}

/// From the piece that has this time on, and what its clock says at 0. Whoever makes the pieces may have begun anew with any of
/// them, with another clock; it's the list of them that says when each is.
fn open_piece(
    app: &Arc<App>,
    all: &Pieces,
    from: Duration,
) -> Option<(AVFormatContextInput, Time)> {
    let piece = all.at(from);
    let file = open(app.pieces(piece, all.starts.len()))?;
    let begins: Time = all.starts.get(piece)?.as_micros().try_into().ok()?;
    // They're cut at whole pictures. The sound of one begins somewhat earlier.
    let pictures = file.find_best_stream(ffi::AVMEDIA_TYPE_VIDEO).ok().flatten();
    let pictures = pictures.and_then(|(index, _)| file.streams().get(index));
    let first = pictures.and_then(|stream| time(stream.start_time, stream.time_base));
    let start = first.unwrap_or_else(|| start(&file)) - begins;
    Some((file, start))
}

/// MP4 and WebM say all we need at their start. With others FFmpeg has to look for it, and with these it
/// would too: it would decode the first picture, all of it, a second time.
#[allow(unsafe_code)]
fn open(mut from: AVIOContextContainer) -> Option<AVFormatContextInput> {
    let from_there = match &mut from {
        AVIOContextContainer::Url(from) => from.as_mut_ptr(),
        AVIOContextContainer::Custom(from) => from.as_mut_ptr(),
    };
    // SAFETY: `avformat_open_input` frees the context itself if it fails, and it's ours if it doesn't; what
    // it reads from is kept with it.
    unsafe {
        let mut file = ffi::avformat_alloc_context();
        let told = file.as_mut()?;
        told.pb = from_there;
        // How much of a file that says less to look at. All of it's downloaded before anything plays, and
        // it would be 5 s; and for a WAV some MB, to see if it isn't surround sound after all.
        told.max_analyze_duration = 500_000;
        told.max_probe_packets = 1;
        let nothing = std::ptr::null_mut();
        if ffi::avformat_open_input(&raw mut file, std::ptr::null(), std::ptr::null(), nothing) < 0
        {
            return None;
        }
        let mut file = AVFormatContextInput::from_raw(NonNull::new(file)?);
        file.io_context = Some(from);
        if !says_everything(&file) && ffi::avformat_find_stream_info(file.as_mut_ptr(), nothing) < 0
        {
            return None;
        }
        Some(file)
    }
}

fn says_everything(file: &AVFormatContextInput) -> bool {
    let format = file.iformat();
    let kind = format.name().to_bytes();
    let known = [&b"mov"[..], b"matroska"].iter().any(|known| kind.starts_with(known));
    known
        && !file.streams().is_empty()
        && file.streams().iter().all(|stream| {
            let about = stream.codecpar();
            match about.codec_type {
                ffi::AVMEDIA_TYPE_VIDEO => about.width > 0 && about.height > 0,
                ffi::AVMEDIA_TYPE_AUDIO => about.sample_rate > 0 && about.ch_layout.nb_channels > 0,
                _ => true,
            }
        })
}

/// When the first thing in it is.
fn start(file: &AVFormatContextInput) -> Time {
    if file.start_time != ffi::AV_NOPTS_VALUE {
        return file.start_time;
    }
    let played = [ffi::AVMEDIA_TYPE_VIDEO, ffi::AVMEDIA_TYPE_AUDIO];
    let streams = file.streams().iter().filter(|it| played.contains(&it.codecpar().codec_type));
    streams.filter_map(|stream| time(stream.start_time, stream.time_base)).min().unwrap_or(0)
}

fn length(file: &AVFormatContextInput) -> Option<Time> {
    if file.duration > 0 {
        return Some(file.duration);
    }
    let streams = file.streams().iter();
    streams.filter_map(|stream| time(stream.duration, stream.time_base)).max().filter(|it| *it > 0)
}
