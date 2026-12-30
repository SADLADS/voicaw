//! A camera for `compare/`, on computers without one: it sees what's in a file, and is there while the file is.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use voicaw_camera::{Error, Picture, Seen};

use super::ways::OnSeen;

const SIZE: (u32, u32) = (1280, 720);

/// `film`: one picture, its brightness and then its colours.
pub fn film(film: PathBuf, mut on_seen: OnSeen) -> Result<Box<dyn Send>, Error> {
    let row = SIZE.0 as usize;
    let bytes = std::fs::read(&film).map_err(|_| Error::NoCamera)?;
    if bytes.len() != row * SIZE.1 as usize * 3 / 2 {
        return Err(Error::Other("another size".into()));
    }
    let ours = Arc::new(());
    let there = Arc::downgrade(&ours);
    thread::spawn(move || {
        while there.strong_count() > 0 {
            if !film.exists() {
                return on_seen(Seen::Lost);
            }
            let (brightness, colour) = bytes.split_at(row * SIZE.1 as usize);
            on_seen(Seen::Picture(Picture { size: SIZE, brightness, colour, row }));
            thread::sleep(Duration::from_millis(33));
        }
    });
    Ok(Box::new(ours))
}
