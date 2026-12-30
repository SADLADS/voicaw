//! A screen or window, and whether it has changed.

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
use crate::nv12::{Drawing, Order};
use crate::watching::Watched;
use crate::{Error, Id, Quality};

/// It's over after so many in a row that couldn't be taken.
const FAILS: u32 = 10;

/// All that's asked of the server is over with its connection.
pub struct Watch {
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
    /// It's drawn whether it has changed or not.
    is_unseen: bool,
    /// So many in a row.
    failed: u32,
}

impl Watch {
    pub fn start(what: Id, quality: Quality) -> Result<Self> {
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
            is_unseen: true,
            failed: 0,
        };
        watch.find()?;
        // Now it's known whether that can be done here.
        watch.draw(true)?;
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
    fn draw(&mut self, is_changed: bool) -> Result<bool> {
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
        self.drawing.draw(
            part.size(),
            (pixels, part.row(), Order::BlueFirst),
            self.quality.height,
        )?;
        Ok(true)
    }
}

impl Watched for Watch {
    fn look(&mut self) -> Result<bool> {
        let is_changed = self.hear()? || self.is_unseen;
        let looked = self.draw(is_changed);
        self.is_unseen = looked.is_err();
        match looked {
            // It was another size already, which is told of in a moment.
            Err(_) if self.failed < FAILS => {
                self.failed += 1;
                self.find()?;
                Ok(false)
            }
            Err(error) => Err(error),
            Ok(is_new) => {
                self.failed = 0;
                Ok(is_new)
            }
        }
    }

    fn drawing(&self) -> &Drawing {
        &self.drawing
    }
}
