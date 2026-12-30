//! X11: what there is, and its pictures through memory that's shared with the server.

mod frames;
mod looks;
mod pointer;
mod sources;
mod watch;

pub use looks::looks;
pub use sources::sources;
pub use watch::Watch;

use x11rb::errors::{ConnectError, ConnectionError, ReplyError, ReplyOrIdError};
use x11rb::protocol::xproto::Window;
use x11rb::rust_connection::RustConnection;

use crate::Error;

type Result<T, E = Error> = std::result::Result<T, E>;

x11rb::atom_manager! {
    /// What windows say of themselves.
    Names: NamesCookie {
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_WM_ICON,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_DIALOG,
        UTF8_STRING,
        WM_STATE,
    }
}

struct Server {
    x: RustConnection,
    root: Window,
}

impl Server {
    fn connect() -> Result<Self> {
        let (x, screen) = x11rb::connect(None)?;
        let root = x11rb::connection::Connection::setup(&x).roots[screen].root;
        Ok(Self { x, root })
    }
}

macro_rules! other {
    ($($error:ty),*) => { $(impl From<$error> for Error {
        fn from(error: $error) -> Self {
            Self::Other(error.to_string())
        }
    })* };
}
other!(ConnectError, ConnectionError, ReplyError, ReplyOrIdError);
