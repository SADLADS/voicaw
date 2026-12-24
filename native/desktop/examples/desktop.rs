//! Uses the real desktop, for compare/desktop.py: shows and closes notifications as it's told on standard
//! input, and says what's clicked.

// What it reads.
#![allow(clippy::print_stdout)]

use std::io;

use voicaw_desktop::notifications::{App, Notification, Notifications, Picture, Place};

fn main() -> io::Result<()> {
    let app = App { id: "voicaw".into(), name: "Voicaw".into() };
    let notifications =
        Notifications::new(app, Place::Desktop, |clicked| println!("clicked {}", clicked.opens))?;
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
