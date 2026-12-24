//! The tray over D-Bus (StatusNotifierItem), as KDE, Xfce, Cinnamon and, with its extension, GNOME show it.

use std::collections::HashMap;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use futures::executor::block_on;
use ksni::blocking::TrayMethods;
use ksni::menu::StandardItem;
use ksni::{Category, Icon, MenuItem, ToolTip};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{ConnectionExt as _, PropMode};
use x11rb::wrapper::ConnectionExt as _;
use zbus::Connection;
use zbus::zvariant::Value;

use super::{Asked, Command, OnAsked, SystemWindow, Unread, Words};
use crate::{App, icon::icon};

/// What trays draw at, on ordinary screens and finer ones.
const SIZES: [u32; 5] = [16, 22, 32, 44, 64];
const WINDOW_SIZE: u32 = 64;

pub(super) struct Commands(Sender<Command>);

impl Commands {
    pub(super) fn send(&self, command: Command) {
        // Fails only when the thread's gone, which it isn't before this is.
        let _ = self.0.send(command);
    }
}

pub(super) fn start(app: App, words: Words, asked: OnAsked) -> io::Result<Commands> {
    let (commands, received) = channel();
    thread::Builder::new().name("tray".into()).spawn(move || run(app, words, &received, asked))?;
    Ok(Commands(commands))
}

fn run(app: App, words: Words, commands: &Receiver<Command>, asked: OnAsked) {
    let mut launcher = Launcher { app: app.id.clone(), connection: None };
    let unread = Unread { label: app.name.clone(), ..Unread::default() };
    let mut dot = false;
    let icons = icons(dot);
    let item = Item { app, words, unread: unread.clone(), icons, asked };
    // Fails only without a D-Bus, so without a tray.
    let tray = item.assume_sni_available(true).spawn().ok();
    let (mut shown, mut window) = (unread, None);
    for command in commands {
        match command {
            Command::Unread(unread) if unread == shown => continue,
            Command::Unread(unread) => {
                if unread.count != shown.count {
                    // Without a D-Bus there's no launcher either.
                    let _ = block_on(launcher.count(unread.count));
                }
                shown = unread.clone();
                if let Some(tray) = &tray {
                    tray.update(|item| {
                        if item.unread.dot != unread.dot {
                            item.icons = self::icons(unread.dot);
                        }
                        item.unread = unread;
                    });
                }
                if dot == shown.dot {
                    continue;
                }
                dot = shown.dot;
            }
            Command::Window(new) => window = new,
        }
        if let Some(SystemWindow::X11(window)) = window {
            // Fails when it's just been closed.
            let _ = set_icon(window, dot);
        }
    }
    if let Some(tray) = tray {
        tray.shutdown().wait();
    }
}

fn icons(dot: bool) -> Vec<Icon> {
    let icon = |size: u32| {
        let mut data = icon(size, dot).pixels;
        // How solid it is comes first here.
        data.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.rotate_right(1));
        Icon { width: size as i32, height: size as i32, data }
    };
    SIZES.map(icon).into()
}

struct Item {
    app: App,
    words: Words,
    unread: Unread,
    icons: Vec<Icon>,
    asked: OnAsked,
}

impl Item {
    fn open(&self) {
        (self.asked)(Asked::Open(ksni::current_xdg_activation_token()));
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        self.app.id.clone()
    }

    fn title(&self) -> String {
        self.app.name.clone()
    }

    fn category(&self) -> Category {
        Category::Communications
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: self.unread.label.clone(), ..ToolTip::default() }
    }

    fn activate(&mut self, _: i32, _: i32) {
        self.open();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let item = |label: &str, activate: fn(&mut Self)| -> MenuItem<Self> {
            // An underline would make the next letter a key for it.
            let label = label.replace('_', "__");
            StandardItem { label, activate: Box::new(activate), ..StandardItem::default() }.into()
        };
        vec![
            item(&self.words.open, |this| this.open()),
            MenuItem::Separator,
            item(&self.words.quit, |this| (this.asked)(Asked::Quit)),
        ]
    }
}

/// The number on the app's icon in docks (KDE, Ubuntu's). It goes when the connection does.
struct Launcher {
    app: String,
    connection: Option<Connection>,
}

impl Launcher {
    async fn count(&mut self, count: u32) -> zbus::Result<()> {
        let connection = match self.connection.take() {
            Some(connection) => connection,
            None => Connection::session().await?,
        };
        let about = HashMap::from([
            ("count", Value::from(i64::from(count))),
            ("count-visible", Value::from(count > 0)),
        ]);
        let app = format!("application://{}.desktop", self.app);
        let (path, name) =
            ("/com/canonical/unity/launcherentry/1", "com.canonical.Unity.LauncherEntry");
        connection.emit_signal(None::<&str>, path, name, "Update", &(app, about)).await?;
        self.connection = Some(connection);
        Ok(())
    }
}

/// Most taskbars on X11 show the window's own icon, and no number.
fn set_icon(window: u32, dot: bool) -> Result<(), Box<dyn std::error::Error>> {
    let (connection, _) = x11rb::connect(None)?;
    let atom = |name: &[u8]| connection.intern_atom(false, name);
    let (property, cardinal) = (atom(b"_NET_WM_ICON")?, atom(b"CARDINAL")?);
    let icon = icon(WINDOW_SIZE, dot);
    let mut data = vec![icon.width, icon.height];
    let colour =
        |[red, green, blue, solid]: &[u8; 4]| u32::from_be_bytes([*solid, *red, *green, *blue]);
    data.extend(icon.pixels.as_chunks().0.iter().map(colour));
    let (property, cardinal) = (property.reply()?.atom, cardinal.reply()?.atom);
    connection.change_property32(PropMode::REPLACE, window, property, cardinal, &data)?.check()?;
    connection.flush()?;
    Ok(())
}
