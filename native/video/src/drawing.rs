use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use voicaw_helper::Helper;

use crate::talk::{Answer, Open, Request};
use crate::{Error, Size, answer, out_of_turn};

#[derive(Debug, PartialEq)]
pub struct Frame {
    /// The picture's own, before it was made smaller.
    pub natural: Size,
    pub size: Size,
    /// Rows from the top, each pixel red, green, blue and how much of it is seen.
    pub pixels: Vec<u8>,
    pub lasts: Duration,
}

/// An open AVIF picture, which may move. Everything here waits for the decoder. After an error it's over.
pub struct Drawing<File> {
    helper: Helper,
    file: File,
    frames: u32,
    times: Option<u32>,
}

impl<File: Read + Seek> Drawing<File> {
    /// `decoder`: where `voicaw-decoder` is.
    pub fn open(decoder: &Path, mut file: File) -> Result<Self, Error> {
        let size = file.seek(SeekFrom::End(0)).map_err(Error::File)?;
        let mut helper = Helper::start(decoder.as_os_str(), &[]).map_err(Error::Stopped)?;
        helper.say(&Open::Drawing { size }, &[]).map_err(Error::Stopped)?;
        match answer(&mut helper, &mut file)?.0 {
            Answer::Drawing { frames, times } => Ok(Self { helper, file, frames, times }),
            Answer::Unreadable => Err(Error::Unreadable),
            _ => Err(out_of_turn()),
        }
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// How often all of it is to be shown. None: for ever.
    pub fn times(&self) -> Option<u32> {
        self.times
    }

    /// At most this big from the next one on. Some stay as big as they are.
    pub fn fit(&mut self, most: Size) -> Result<(), Error> {
        self.helper.say(&Request::Fit(most), &[]).map_err(Error::Stopped)
    }

    /// The next one, or None after the last. Then the first again.
    pub fn frame(&mut self) -> Result<Option<Frame>, Error> {
        let ask = Request::Picture { from: Duration::ZERO };
        self.helper.say(&ask, &[]).map_err(Error::Stopped)?;
        match answer(&mut self.helper, &mut self.file)? {
            (Answer::Frame { natural, size, lasts }, pixels) => {
                let length = u64::from(size.width) * u64::from(size.height) * 4;
                if pixels.len() as u64 != length {
                    return Err(out_of_turn());
                }
                Ok(Some(Frame { natural, size, pixels, lasts }))
            }
            (Answer::End, _) => Ok(None),
            (Answer::Unreadable, _) => Err(Error::Unreadable),
            _ => Err(out_of_turn()),
        }
    }
}
