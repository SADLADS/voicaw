//! Takes videos, sounds and AVIF pictures apart and decodes them with FFmpeg, for the program that started this one
//! (`voicaw_video`), until it's done. It opens no files and no addresses: it's given what it reads.

mod avif;
mod bright;
mod drawing;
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

use avif::Avif;
use drawing::{Drawing, Made};
use file::App;
use source::Source;

/// A video of 8,192x4,320 needs about 2 GB, and what drives a graphics card some more.
const MEMORY: usize = 6 << 30;
/// For one picture, or finding the place to go on from. Waiting for the download doesn't count.
const TIME: Duration = Duration::from_secs(20);
/// A picture's file.
const MOST: u64 = 256 << 20;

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
    match app.hear()? {
        Open::Video { size, graphics_card } => {
            video(&app, app.timed(|| Source::open(&app, size, graphics_card)))
        }
        Open::Pieces { pieces, from, graphics_card } => {
            video(&app, app.timed(|| Source::open_pieces(&app, pieces, from, graphics_card)))
        }
        Open::Drawing { size } => drawing(&app, size),
    }
}

/// The next thing asked for. None once nobody's there any more.
fn asked(app: &App) -> io::Result<Option<Request>> {
    match app.hear() {
        Ok(request) => Ok(Some(request)),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
        Err(error) => Err(error),
    }
}

fn drawing(app: &App, size: u64) -> io::Result<()> {
    let file = app.timed(|| app.whole(size, MOST));
    let opened = file.as_deref().and_then(Avif::new).zip(Drawing::new());
    let Some((avif, mut drawing)) = opened else { return app.say(&Answer::Unreadable, &[]) };
    app.say(&Answer::Drawing { frames: avif.frames.len() as u32, times: avif.times }, &[])?;
    let mut frames = avif.frames.iter();
    while let Some(request) = asked(app)? {
        match request {
            Request::Picture { .. } => match frames.next() {
                Some(frame) => match app.timed(|| drawing.make(&avif, frame)) {
                    Some(Made { natural, size, pixels }) => {
                        app.say(&Answer::Frame { natural, size, lasts: frame.lasts }, &pixels)?;
                    }
                    None => return app.say(&Answer::Unreadable, &[]),
                },
                None => {
                    frames = avif.frames.iter();
                    drawing.restart();
                    app.say(&Answer::End, &[])?;
                }
            },
            Request::Fit(most) => drawing.most = most,
            Request::Sound | Request::Seek(_) => return Err(io::ErrorKind::InvalidInput.into()),
        }
    }
    Ok(())
}

fn video(app: &App, opened: Option<Source>) -> io::Result<()> {
    let Some(mut source) = opened else { return app.say(&Answer::Unreadable, &[]) };
    let About { picture, sound, length } = source.about();
    app.say(&Answer::Opened(About { picture, sound, length }), &[])?;
    while let Some(request) = asked(app)? {
        match request {
            Request::Picture { from } => match app.timed(|| source.picture(from))? {
                Some(Picture { at, size, pixels }) => {
                    app.say(&Answer::Picture { at, size }, &pixels)?;
                    source.done_with(pixels);
                }
                None => app.say(&Answer::End, &[])?,
            },
            Request::Sound => match app.timed(|| source.sound())? {
                Some((at, samples)) => app.say(&Answer::Sound { at }, &samples)?,
                None => app.say(&Answer::End, &[])?,
            },
            Request::Seek(to) => source.seek(to),
            Request::Fit(most) => source.fit(most),
        }
    }
    Ok(())
}
