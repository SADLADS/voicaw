//! What each looks like in a list to choose from.

use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};

use super::frames::{Frames, Part};
use super::{Names, Result, Server};
use crate::nv12::{PIXEL, Smaller};
use crate::{ICON, Id, Look, Small, small};

/// Several icons of the largest size there usually is, in pixels.
const MOST: u32 = 4 * 256 * 256;

/// Of each of these, in the same order. Takes a while for many.
pub fn looks(ids: &[Id]) -> Vec<Look> {
    let looks = || -> Result<Vec<Look>> {
        let server = Server::connect()?;
        let names = Names::new(&server.x)?.reply()?;
        server.x.composite_query_version(0, 4)?.reply()?;
        let mut frames = Frames::new(&server)?;
        // One that's gone meanwhile has neither.
        let look = |id: &Id| match *id {
            Id::Screen(name) => {
                let part = server.screen(name);
                let picture = part.and_then(|part| picture(&server, &mut frames, part)).ok();
                Look { picture, icon: None }
            }
            Id::Window(window) => {
                let window = window as Window;
                let picture = server.window_picture(window, &mut frames).ok().flatten();
                Look { picture, icon: server.icon(window, &names).ok().flatten() }
            }
        };
        Ok(ids.iter().map(look).collect())
    };
    looks().unwrap_or_else(|_| ids.iter().map(|_| Look::default()).collect())
}

fn picture(server: &Server, frames: &mut Frames, part: Part) -> Result<Small> {
    let pixels = frames.take(server, part)?;
    let size = small(part.size(), crate::LOOK);
    let mut small = shrunk((part.size(), size), (pixels, part.row()))?;
    // There's nothing to be seen through it.
    for pixel in small.pixels.as_chunks_mut::<PIXEL>().0 {
        pixel[3] = 255;
    }
    Ok(small)
}

fn shrunk((from, to): ((u32, u32), (u32, u32)), (pixels, row): (&[u8], usize)) -> Result<Small> {
    let mut small = vec![0; to.0 as usize * to.1 as usize * PIXEL];
    Smaller::default().resize((from, to), (pixels, row), &mut small)?;
    Ok(Small { width: to.0, height: to.1, pixels: small })
}

impl Server {
    fn window_picture(&self, window: Window, frames: &mut Frames) -> Result<Option<Small>> {
        // It has a picture of its own then, whatever is in front of it. On most desktops it does already.
        self.x.composite_redirect_window(window, Redirect::AUTOMATIC)?.check()?;
        let part = self.of_window(window)?;
        let picture = part.map(|part| picture(self, frames, part));
        if let Some(part) = part {
            self.x.free_pixmap(part.of)?;
        }
        self.x.composite_unredirect_window(window, Redirect::AUTOMATIC)?;
        picture.transpose()
    }

    /// The smallest that's large enough, or else the largest.
    fn icon(&self, window: Window, names: &Names) -> Result<Option<Small>> {
        let kind = AtomEnum::CARDINAL;
        let it = self.x.get_property(false, window, names._NET_WM_ICON, kind, 0, MOST)?.reply()?;
        let words: Vec<u32> = it.value32().into_iter().flatten().collect();
        let mut icons = icons(&words);
        icons.sort_by_key(|((width, _), _)| *width);
        let large = icons.iter().position(|((width, _), _)| *width >= ICON.0);
        let Some((from, pixels)) = icons.get(large.unwrap_or(icons.len().saturating_sub(1))) else {
            return Ok(None);
        };
        let pixels: Vec<u8> = pixels.iter().flat_map(|it| it.to_le_bytes()).collect();
        let to = small(*from, ICON);
        shrunk((*from, to), (&pixels, from.0 as usize * PIXEL)).map(Some)
    }
}

/// Each says how large it is, then has its pixels.
fn icons(mut words: &[u32]) -> Vec<((u32, u32), &[u32])> {
    let mut found = Vec::new();
    while let [width @ 1..=1024, height @ 1..=1024, rest @ ..] = words {
        let Some((pixels, after)) = rest.split_at_checked((width * height) as usize) else { break };
        found.push(((*width, *height), pixels));
        words = after;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_say_how_large_they_are() {
        let words = [2, 1, 7, 8, 1, 1, 9];
        assert_eq!(icons(&words), [((2, 1), &[7, 8][..]), ((1, 1), &[9][..])]);
        // Cut off, or nonsense.
        assert_eq!(
            icons(&words[..3]).len() + icons(&[0, 5]).len() + icons(&[u32::MAX; 9]).len(),
            0
        );
    }
}
