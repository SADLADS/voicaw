//! The system's own notifications. Silent: the app plays its own sounds.

use std::io;
use std::thread;

#[cfg(target_os = "linux")]
#[path = "notifications/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "notifications/windows.rs"]
mod system;

/// Nobody reads more, and some systems lay out all they're given.
const MOST_TITLE: usize = 200;
const MOST_BODY: usize = 500;

#[derive(Clone, Debug)]
pub struct Notification {
    /// What it's about: a newer one about the same takes its place, and `close` takes it down.
    pub tag: Option<String>,
    pub title: String,
    pub body: String,
    pub picture: Option<Picture>,
    /// Given back when it's clicked.
    pub opens: String,
    /// "Open", in their language: some Linux desktops show a button for it.
    pub open_label: String,
}

/// Rows from the top, each pixel red, green, blue and how solid it is.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} x {}", self.width, self.height)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clicked {
    pub opens: String,
    /// On Wayland, what lets the window come to the front.
    pub token: Option<String>,
}

enum Command {
    Show(Notification),
    Close(String),
}

/// Where they're shown.
#[derive(Clone, Debug)]
pub enum Place {
    /// On Linux, whatever the desktop shows them with.
    Desktop,
    /// Another D-Bus than the desktop's, by its address.
    #[cfg(target_os = "linux")]
    Bus(String),
}

/// Who they're from.
#[derive(Clone, Debug)]
pub struct App {
    /// What the system knows it by: on Linux the name of its .desktop file, on Windows its AppUserModelID.
    pub id: String,
    pub name: String,
}

pub struct Notifications(system::Commands);

impl Notifications {
    /// `clicked` is called on another thread. Nothing's connected to until the first is shown.
    pub fn new(
        app: App,
        place: Place,
        clicked: impl Fn(Clicked) + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let (commands, received) = system::channel();
        thread::Builder::new()
            .name("notifications".into())
            .spawn(move || system::run(&app, &place, received, Box::new(clicked)))?;
        Ok(Self(commands))
    }

    /// Without anything to show them, it's as if nobody looked.
    pub fn show(&self, mut notification: Notification) {
        let shorten = |text: &mut String, most| {
            if let Some((end, _)) = text.char_indices().nth(most) {
                text.truncate(end);
            }
        };
        shorten(&mut notification.title, MOST_TITLE);
        shorten(&mut notification.body, MOST_BODY);
        shorten(&mut notification.open_label, MOST_TITLE);
        // One that isn't what it says could make the desktop read past its end.
        notification.picture = notification.picture.filter(|picture| {
            let length = u64::from(picture.width) * u64::from(picture.height) * 4;
            length > 0 && length == picture.pixels.len() as u64
        });
        system::send(&self.0, Command::Show(notification));
    }

    pub fn close(&self, tag: &str) {
        system::send(&self.0, Command::Close(tag.into()));
    }
}
