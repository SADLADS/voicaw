//! Pictures of a screen or window, as it changes.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection as _;
use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
use x11rb::protocol::damage::{ConnectionExt as _, Damage, ReportLevel};
use x11rb::protocol::randr::{ConnectionExt as _, NotifyMask};
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt as _, EventMask, Pixmap, Rectangle, Window,
};
use x11rb::protocol::{Event, xproto};

use super::frames::{Frames, Part};
use super::pointer::Pointer;
use super::{Result, Server};
use crate::nv12::Drawing;
use crate::{AGAIN, ENDING, Error, Id, Picture, Quality};

/// It's over after so many in a row that couldn't be taken.
const FAILS: u32 = 10;

/// Pictures come until this is dropped.
pub struct Sharing {
    stop: Sender<()>,
    /// Ends when the thread has.
    over: Receiver<()>,
}

impl Sharing {
    /// `on_picture` is called on a thread of its own, which may take its time: pictures it's too slow for are
    /// left out. It's dropped when there's nothing more to come, by itself if the window's closed.
    pub fn start(
        what: Id,
        quality: Quality,
        on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    ) -> Result<Self> {
        let (stop, stopped) = channel();
        let (started, wait) = sync_channel(1);
        let (ending, over) = channel::<()>();
        let body = move || {
            let _ending = ending;
            match Watch::start(what, quality) {
                Ok(mut watch) => {
                    let _ = started.send(Ok(()));
                    // A server that's gone ends it, like a window that's gone.
                    let _ = watch.run(&stopped, on_picture);
                }
                Err(error) => _ = started.send(Err(error)),
            }
        };
        let thread = thread::Builder::new().name("screen".into()).spawn(body);
        thread.map_err(|error| Error::Other(error.to_string()))?;
        wait.recv().unwrap_or(Err(Error::Gone))?;
        Ok(Self { stop, over })
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        // So that nothing's seen after.
        let _ = self.over.recv_timeout(ENDING);
    }
}

/// All that's asked of the server is over with its connection.
struct Watch {
    server: Server,
    what: Id,
    quality: Quality,
    damage: Damage,
    /// A window's own picture, whatever is in front of it. Another one each time it has another size.
    pixmap: Option<Pixmap>,
    /// None while there's nothing to be seen of it.
    part: Option<Part>,
    frames: Frames,
    pointer: Pointer,
    drawing: Drawing,
}

impl Watch {
    fn start(what: Id, quality: Quality) -> Result<Self> {
        let server = Server::connect()?;
        let x = &server.x;
        x.damage_query_version(1, 1)?.reply()?;
        let frames = Frames::new(&server)?;
        let pointer = Pointer::new(&server)?;
        let drawable = match what {
            Id::Screen(_) => {
                x.randr_select_input(server.root, NotifyMask::SCREEN_CHANGE)?;
                server.root
            }
            Id::Window(window) => {
                let window = window as Window;
                let about = EventMask::STRUCTURE_NOTIFY;
                let about = ChangeWindowAttributesAux::new().event_mask(about);
                let there = x.change_window_attributes(window, &about)?.check();
                there.map_err(|_| Error::Gone)?;
                x.composite_query_version(0, 4)?.reply()?;
                x.composite_redirect_window(window, Redirect::AUTOMATIC)?.check()?;
                window
            }
        };
        let damage = x.generate_id()?;
        x.damage_create(damage, drawable, ReportLevel::BOUNDING_BOX)?.check()?;
        let drawing = Drawing::default();
        let mut watch = Self {
            server,
            what,
            quality,
            damage,
            pixmap: None,
            part: None,
            frames,
            pointer,
            drawing,
        };
        watch.find()?;
        // Now it's known whether that can be done here.
        watch.look(true)?;
        Ok(watch)
    }

    /// Where it is and how large.
    fn find(&mut self) -> Result<()> {
        let x = &self.server.x;
        if let Some(old) = self.pixmap.take() {
            x.free_pixmap(old)?;
        }
        self.part = None;
        let window = match self.what {
            Id::Screen(name) => {
                let screens = self.server.screens()?;
                let it = screens.iter().find(|it| it.name as isize == name).ok_or(Error::Gone)?;
                let (x, y, width, height) = (it.x, it.y, it.width, it.height);
                self.part = Some(Part { of: self.server.root, x, y, width, height });
                return Ok(());
            }
            Id::Window(window) => window as Window,
        };
        let pixmap = x.generate_id()?;
        // It has none while it isn't shown.
        if x.composite_name_window_pixmap(window, pixmap)?.check().is_err() {
            x.get_geometry(window)?.reply().map_err(|_| Error::Gone)?;
            return Ok(());
        }
        self.pixmap = Some(pixmap);
        let it = x.get_geometry(pixmap)?.reply()?;
        // It has the window's border round it, which only old programs have.
        let border = x.get_geometry(window)?.reply().map_err(|_| Error::Gone)?.border_width;
        let inside = |length: u16| length.saturating_sub(2 * border).max(1);
        let (x, y) = (border as i16, border as i16);
        let (width, height) = (inside(it.width), inside(it.height));
        self.part = Some(Part { of: pixmap, x, y, width, height });
        Ok(())
    }

    /// Whether any of it has changed.
    fn hear(&mut self) -> Result<bool> {
        let (mut is_drawn, mut is_other, mut is_damaged) = (false, false, false);
        while let Some(event) = self.server.x.poll_for_event()? {
            match event {
                Event::DamageNotify(it) => {
                    is_damaged = true;
                    is_drawn |= self.pixmap.is_some()
                        || self.part.is_some_and(|part| {
                            let Rectangle { x, y, width, height } = it.area;
                            let meets = |from: i16, long: u16, other: i16, others: u16| {
                                i32::from(from) < i32::from(other) + i32::from(others)
                                    && i32::from(other) < i32::from(from) + i32::from(long)
                            };
                            meets(x, width, part.x, part.width)
                                && meets(y, height, part.y, part.height)
                        });
                }
                Event::XfixesCursorNotify(_) => self.pointer.changes(),
                Event::DestroyNotify(it) if Id::Window(it.window as isize) == self.what => {
                    return Err(Error::Gone);
                }
                // Moved, it's the same.
                Event::ConfigureNotify(xproto::ConfigureNotifyEvent { width, height, .. }) => {
                    let is_same = |it: Part| (it.width, it.height) == (width, height);
                    is_other |= !self.part.is_some_and(is_same);
                }
                Event::MapNotify(_) | Event::RandrScreenChangeNotify(_) => is_other = true,
                _ => {}
            }
        }
        if is_damaged {
            // From now on it's told of again.
            self.server.x.damage_subtract(self.damage, x11rb::NONE, x11rb::NONE)?;
        }
        if is_other {
            self.find()?;
        }
        Ok(is_drawn || is_other)
    }

    /// Whether there's another picture.
    fn look(&mut self, is_changed: bool) -> Result<bool> {
        let Some(part) = self.part else { return Ok(false) };
        let window = self.pixmap.and(match self.what {
            Id::Window(window) => Some(window as Window),
            Id::Screen(_) => None,
        });
        let has_moved = self.pointer.moves(&self.server, window, part)?;
        if !is_changed && !has_moved {
            return Ok(false);
        }
        let pixels = self.frames.take(&self.server, part)?;
        self.pointer.draw(pixels, part);
        self.drawing.draw(part.size(), (pixels, part.row()), self.quality.height)?;
        Ok(true)
    }

    fn run(
        &mut self,
        stopped: &Receiver<()>,
        mut on_picture: impl FnMut(Picture<'_>),
    ) -> Result<()> {
        let every = Duration::from_secs(1) / self.quality.per_second.max(1);
        let mut turn = Instant::now();
        let mut last = None;
        let mut failed = 0;
        loop {
            match stopped.recv_timeout(turn.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Timeout) => {}
                _ => return Ok(()),
            }
            let now = Instant::now();
            let is_changed = self.hear()? || last.is_none() || failed > 0;
            let is_new = match self.look(is_changed) {
                Ok(is_new) => {
                    failed = 0;
                    is_new
                }
                // It was another size already, which is told of in a moment.
                Err(_) if failed < FAILS => {
                    failed += 1;
                    self.find()?;
                    false
                }
                Err(error) => return Err(error),
            };
            if is_new || last.is_some_and(|last| now - last >= AGAIN) {
                self.drawing.give(now, &mut on_picture);
                last = Some(now);
            }
            // Not from now, or each would be a little later than the last. But none to catch up on.
            turn += every;
            if turn < now {
                turn = now + every;
            }
        }
    }
}
