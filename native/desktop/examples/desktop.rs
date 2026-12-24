//! Uses the real desktop, for compare/desktop.py: notifications and the tray, as it's told on standard
//! input, and says what's clicked.

// What it reads.
#![allow(clippy::print_stdout)]

use std::io;

use voicaw_desktop::notifications::{Notification, Notifications};
#[cfg(target_os = "linux")]
use voicaw_desktop::tray::SystemWindow;
use voicaw_desktop::tray::{Tray, Unread, Words};
use voicaw_desktop::{App, Picture, Place};

fn main() -> io::Result<()> {
    let app = App { id: "voicaw".into(), name: "Voicaw".into() };
    let notifications = Notifications::new(app.clone(), Place::Desktop, |clicked| {
        println!("clicked {}", clicked.opens)
    })?;
    let words = Words { open: "Open_Voicaw".into(), quit: "Quit".into() };
    let tray = Tray::new(app, words, |asked| println!("asked {asked:?}"))?;
    for line in io::stdin().lines() {
        let line = line?;
        match line.split_once(' ') {
            Some(("notify", tag)) => notifications.show(Notification {
                tag: Some(tag.into()),
                title: format!("Someone in {tag}"),
                body: "Is <b>1</b> & 2 fine?\nมาเลย 👋".into(),
                picture: Some(picture(96)),
                opens: format!("/{tag}"),
                open_label: "Open".into(),
            }),
            Some(("close", tag)) => notifications.close(tag),
            Some(("unread", count)) => {
                let count = count.parse().unwrap_or(0);
                let label = format!("Voicaw: {count} unread");
                tray.set_unread(Unread { count, dot: count > 0, label });
            }
            #[cfg(target_os = "linux")]
            Some(("window", id)) => tray.set_window(id.parse().ok().map(SystemWindow::X11)),
            _ => return Ok(()),
        }
    }
    Ok(())
}

/// A round one, red on the left and blue on the right.
fn picture(size: u32) -> Picture {
    let middle = size as f32 / 2.;
    let pixel = |at: u32| {
        let (x, y) = ((at % size) as f32 + 0.5, (at / size) as f32 + 0.5);
        let solid = if (x - middle).hypot(y - middle) < middle { 255 } else { 0 };
        if x < middle { [230, 40, 40, solid] } else { [40, 60, 230, solid] }
    };
    Picture { width: size, height: size, pixels: (0..size * size).flat_map(pixel).collect() }
}
