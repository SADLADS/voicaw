//! The app at the other end, and the file it holds.

use std::io::{self, BufReader, BufWriter, Stdin, Stdout};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rsmpeg::avformat::{AVIOContextContainer, AVIOContextCustom};
use rsmpeg::avutil::AVMem;
use rsmpeg::ffi;
use serde::Serialize;
use serde::de::DeserializeOwned;
use voicaw_helper::{Watch, hear, say};
use voicaw_video::Pieces;
use voicaw_video::talk::{Answer, Bytes};

/// Asked for at once: a piece of an encrypted file.
const PART: usize = 256 * 1024;

pub struct App {
    pipes: Mutex<(BufReader<Stdin>, BufWriter<Stdout>)>,
    watch: Watch,
}

impl App {
    pub fn new(time: Duration) -> io::Result<Self> {
        let pipes = (BufReader::new(io::stdin()), BufWriter::new(io::stdout()));
        Ok(Self { pipes: Mutex::new(pipes), watch: Watch::new(time)? })
    }

    /// The process ends if this takes too long.
    pub fn timed<Done>(&self, work: impl FnOnce() -> Done) -> Done {
        self.watch.timed(work)
    }

    pub fn hear<Message: DeserializeOwned>(&self) -> io::Result<Message> {
        let mut pipes = self.pipes.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(hear(&mut pipes.0)?.0)
    }

    pub fn say(&self, message: &impl Serialize, bytes: &[u8]) -> io::Result<()> {
        let mut pipes = self.pipes.lock().unwrap_or_else(PoisonError::into_inner);
        say(&mut pipes.1, message, bytes)
    }

    /// Part of the file. In `timed` work only, as that's when FFmpeg reads.
    fn read(&self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        self.watch.resting(|| {
            let mut pipes = self.pipes.lock().unwrap_or_else(PoisonError::into_inner);
            say(&mut pipes.1, &Answer::Need { at, length: into.len() as u32 }, &[])?;
            let (said, bytes) = hear(&mut pipes.0)?;
            match said {
                Bytes::Here if bytes.len() <= into.len() => {
                    into[..bytes.len()].copy_from_slice(&bytes);
                    Ok(bytes.len())
                }
                _ => Err(io::ErrorKind::InvalidData.into()),
            }
        })
    }

    /// All of the file, if it's no larger than this. In `timed` work only.
    pub fn whole(&self, size: u64, most: u64) -> Option<Vec<u8>> {
        let mut all = vec![0; usize::try_from(size).ok().filter(|_| size <= most)?];
        let mut at = 0;
        while at < all.len() {
            let end = all.len().min(at + PART);
            at += self.read(at as u64, &mut all[at..end]).ok().filter(|read| *read > 0)?;
        }
        Some(all)
    }

    /// The pieces from this one on, as FFmpeg reads them: one after the other, never back.
    pub fn pieces(self: &Arc<Self>, first: usize, count: usize) -> AVIOContextContainer {
        let (app, mut piece, mut at) = (self.clone(), first, 0_u64);
        let read = move |_: &mut Vec<u8>, into: &mut [u8]| {
            let length = into.len().min(PART);
            while piece < count {
                match app.read(Pieces::place(piece, at), &mut into[..length]) {
                    Ok(0) => (piece, at) = (piece + 1, 0),
                    Ok(read) => {
                        at += read as u64;
                        return read as i32;
                    }
                    Err(_) => return ffi::AVERROR_EXTERNAL,
                }
            }
            ffi::AVERROR_EOF
        };
        let read = Some(Box::new(read) as _);
        let buffer = AVMem::new(PART);
        let custom = AVIOContextCustom::alloc_context(buffer, false, Vec::new(), read, None, None);
        AVIOContextContainer::Custom(custom)
    }

    /// The file, as FFmpeg reads it.
    pub fn file(self: &Arc<Self>, size: u64) -> AVIOContextContainer {
        const FAILED: i32 = ffi::AVERROR_EXTERNAL;
        const END: i32 = ffi::AVERROR_EOF;
        let place = Arc::new(Mutex::new(0_u64));
        let (app, at) = (self.clone(), place.clone());
        let read = move |_: &mut Vec<u8>, into: &mut [u8]| {
            let mut at = at.lock().unwrap_or_else(PoisonError::into_inner);
            let length = into.len().min(PART);
            match app.read(*at, &mut into[..length]) {
                Ok(0) => END,
                Ok(read) => {
                    *at += read as u64;
                    read as i32
                }
                Err(_) => FAILED,
            }
        };
        let seek = move |_: &mut Vec<u8>, to: i64, how: i32| {
            // FFmpeg also asks the size this way; and may add that it doesn't mind it taking long.
            let how = how as u32 & !ffi::AVSEEK_FORCE;
            let mut at = place.lock().unwrap_or_else(PoisonError::into_inner);
            let from = match how {
                ffi::AVSEEK_SIZE => return size as i64,
                ffi::SEEK_SET => 0,
                ffi::SEEK_CUR => *at,
                ffi::SEEK_END => size,
                _ => return FAILED.into(),
            };
            match from.checked_add_signed(to) {
                Some(to) => {
                    *at = to;
                    to as i64
                }
                None => FAILED.into(),
            }
        };
        AVIOContextContainer::Custom(AVIOContextCustom::alloc_context(
            AVMem::new(PART),
            false,
            Vec::new(),
            Some(Box::new(read)),
            None,
            Some(Box::new(seek)),
        ))
    }
}
