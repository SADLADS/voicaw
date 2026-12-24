//! Takes videos and sounds apart and decodes them with FFmpeg, for the program that started this one
//! (`voicaw_video`), until it's done. It opens no files and no addresses: it's given what it reads.

mod bright;
mod file;
mod picture;
#[cfg(unix)]
mod smaller;
mod sound;
mod source;

use std::io;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use rsmpeg::ffi;
use voicaw_helper::limit_memory;
use voicaw_video::talk::{Answer, Open, Request};
use voicaw_video::{About, Picture};

use file::App;
use source::Source;

/// A video of 8,192x4,320 needs about 2 GB, and what drives a graphics card some more.
const MEMORY: usize = 6 << 30;
/// For one picture, or finding the place to go on from. Waiting for the download doesn't count.
const TIME: Duration = Duration::from_secs(20);

fn main() -> ExitCode {
    // It would tell what's in the file.
    #[allow(unsafe_code)]
    // SAFETY: it only sets a number.
    unsafe {
        ffi::av_log_set_level(ffi::AV_LOG_QUIET);
    }
    match limit_memory(MEMORY).and_then(|()| run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn run() -> io::Result<()> {
    let app = Arc::new(App::new(TIME)?);
    let open: Open = app.hear()?;
    let opened = app.timed(|| Source::open(&app, open.size, open.graphics_card));
    let Some(mut source) = opened else { return app.say(&Answer::Unreadable, &[]) };
    let About { picture, sound, length } = source.about();
    app.say(&Answer::Opened(About { picture, sound, length }), &[])?;
    loop {
        match app.hear() {
            Ok(Request::Picture { from }) => match app.timed(|| source.picture(from))? {
                Some(Picture { at, size, pixels }) => {
                    app.say(&Answer::Picture { at, size }, &pixels)?;
                    source.done_with(pixels);
                }
                None => app.say(&Answer::End, &[])?,
            },
            Ok(Request::Sound) => match app.timed(|| source.sound())? {
                Some((at, samples)) => app.say(&Answer::Sound { at }, &samples)?,
                None => app.say(&Answer::End, &[])?,
            },
            Ok(Request::Seek(to)) => source.seek(to),
            Ok(Request::Fit(most)) => source.fit(most),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        }
    }
}
