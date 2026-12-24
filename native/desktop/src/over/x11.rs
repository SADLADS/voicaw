use std::{error::Error, io, sync::Arc, thread};

use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        shape::{self, ConnectionExt as _},
        xproto::{
            ChangeWindowAttributesAux, ClipOrdering, ConfigureWindowAux, ConnectionExt as _,
            EventMask, InputFocus, StackMode, Window,
        },
    },
    rust_connection::RustConnection,
};

use super::{Place, SystemWindow, Touch};

type Done<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

pub(super) struct Over {
    connection: Arc<RustConnection>,
    window: Window,
    /// Who had the keyboard.
    before: Option<Window>,
}

impl Over {
    pub(super) fn show(window: SystemWindow, touch: Touch, place: Place) -> io::Result<Self> {
        let SystemWindow::X11(window) = window;
        Self::start(window, touch, place).map_err(io::Error::other)
    }

    fn start(window: Window, touch: Touch, place: Place) -> Done<Self> {
        let (it, screen) = x11rb::connect(None)?;
        let root = it.setup().roots[screen].root;
        let hears = |mask| ChangeWindowAttributesAux::new().event_mask(mask);
        it.change_window_attributes(window, &hears(EventMask::STRUCTURE_NOTIFY))?.check()?;
        it.change_window_attributes(root, &hears(EventMask::PROPERTY_CHANGE))?.check()?;
        it.configure_window(window, &to(place))?.check()?;
        if touch == Touch::Through {
            let (set, input, nothing) = (shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED);
            it.shape_rectangles(set, input, nothing, window, 0, 0, &[])?.check()?;
        }
        it.map_window(window)?.check()?;
        raise(&it, window)?;
        let before = match touch {
            Touch::Through => None,
            // The window manager doesn't look after such windows, so it doesn't give it the keyboard either.
            Touch::Takes => {
                let before = it.get_input_focus()?.reply()?.focus;
                give_keyboard(&it, window)?;
                Some(before)
            }
        };
        let connection = Arc::new(it);
        let watched = connection.clone();
        thread::Builder::new().name("over".into()).spawn(move || watch(&watched, window))?;
        Ok(Self { connection, window, before })
    }

    pub(super) fn place(&self, place: Place) -> io::Result<()> {
        let moved =
            || Done::Ok(self.connection.configure_window(self.window, &to(place))?.check()?);
        moved().map_err(io::Error::other)
    }
}

impl Drop for Over {
    /// Before the window's gone: with it the keyboard would go to nobody, and window managers then take it.
    fn drop(&mut self) {
        let Some(before) = self.before else { return };
        let give_back = || {
            // Unless somebody has taken it since.
            if self.connection.get_input_focus()?.reply()?.focus == self.window {
                give_keyboard(&self.connection, before)?;
            }
            Done::Ok(())
        };
        // Fails when who had it is gone as well.
        let _ = give_back();
    }
}

fn to(place: Place) -> ConfigureWindowAux {
    let (width, height) = (place.width.max(1), place.height.max(1));
    ConfigureWindowAux::new().x(place.left).y(place.top).width(width).height(height)
}

fn give_keyboard(connection: &RustConnection, window: Window) -> Done {
    let now = x11rb::CURRENT_TIME;
    Ok(connection.set_input_focus(InputFocus::PARENT, window, now)?.check()?)
}

fn raise(connection: &RustConnection, window: Window) -> Done {
    let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    connection.configure_window(window, &above)?;
    Ok(connection.flush()?)
}

/// Keeps it above whatever the window manager puts on top, until it's closed.
fn watch(connection: &RustConnection, window: Window) {
    let named = |name: &[u8]| Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let moved = [named(b"_NET_CLIENT_LIST_STACKING"), named(b"_NET_ACTIVE_WINDOW")];
    // Ends without X11, as the whole app does.
    while let Ok(event) = connection.wait_for_event() {
        match event {
            Event::PropertyNotify(it) if moved.contains(&Some(it.atom)) => {
                if raise(connection, window).is_err() {
                    return;
                }
            }
            Event::DestroyNotify(it) if it.window == window => return,
            _ => {}
        }
    }
}
