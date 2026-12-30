//! Shares the first screen, or the first window with `<name>` in its title, for five seconds: how many pictures
//! came, how long each took, and the last one as a file any picture program opens (PPM).
//!   share <file> [height] [a second] [name]
//! On Linux with `--asked` for the name it's what the desktop asks for, as on Wayland, and until that ends.
#![allow(clippy::print_stdout)]

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {}

#[cfg(any(windows, target_os = "linux"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use voicaw_screen::{Id, Picture, Quality, Sharing, sources};

    let mut arguments = std::env::args().skip(1);
    let file = arguments.next().ok_or("share <file> [height] [a second] [name]")?;
    let height = arguments.next().and_then(|height| height.parse().ok());
    let per_second = arguments.next().and_then(|count| count.parse().ok()).unwrap_or(60);
    let name = arguments.next();

    #[derive(Default)]
    struct Seen {
        took: Vec<Duration>,
        last: Vec<u8>,
        size: (u32, u32),
    }
    let seen = Arc::new(Mutex::new(Seen::default()));
    let kept = seen.clone();
    let on_picture = move |picture: Picture<'_>| {
        if let Ok(mut seen) = kept.lock() {
            seen.took.push(picture.took);
            seen.size = (picture.width, picture.height);
            seen.last.clear();
            for y in 0..picture.height as usize {
                for x in 0..picture.width as usize {
                    let bright =
                        f32::from(picture.brightness[y * picture.brightness_row + x]) - 16.;
                    let at = y / 2 * picture.colour_row + x / 2 * 2;
                    let colour = |at: usize| f32::from(picture.colour[at]) - 128.;
                    let (blue, red) = (colour(at), colour(at + 1));
                    let pixel = [1.596 * red, -0.392 * blue - 0.813 * red, 2.017 * blue];
                    seen.last.extend(pixel.map(|part| (1.164 * bright + part).round() as u8));
                }
            }
        }
    };
    let quality = Quality { height, per_second };
    if name.as_deref() == Some("--asked") {
        #[cfg(target_os = "linux")]
        {
            use futures::channel::oneshot::channel;
            use futures::executor::block_on;
            use futures::future::{Either, select};
            use voicaw_desktop::{App, Place, screen};
            let app = App { id: "voicaw".into(), name: "Voicaw".into() };
            let chosen = block_on(screen::ask(&app, &Place::Desktop))?.ok_or("nothing chosen")?;
            let screen::Chosen { pipewire, node, mut session } = chosen;
            let (there, no_more) = channel::<()>();
            let on_picture = move |picture: Picture<'_>| {
                let _there = &there;
                on_picture(picture);
            };
            let sharing = Sharing::start_chosen((pipewire, node), quality, on_picture)?;
            println!("sharing");
            let ends = std::pin::pin!(session.ends());
            // Whoever's told of the pictures is gone.
            let over = match block_on(select(ends, no_more)) {
                Either::Left(_) => "by the portal",
                Either::Right(_) => "by PipeWire",
            };
            println!("over, says {over}");
            drop(sharing);
        }
    } else {
        let sources = sources();
        for source in &sources {
            println!("{source:?}");
        }
        let wanted = sources.iter().find(|source| match &name {
            Some(name) => source.name.contains(name.as_str()),
            None => matches!(source.id, Id::Screen(_)),
        });
        let wanted = wanted.ok_or("no such thing")?;
        let sharing = Sharing::start(wanted.id, quality, on_picture)?;
        std::thread::sleep(Duration::from_secs(5));
        drop(sharing);
    }
    let mut seen = seen.lock().map_err(|_| "it failed")?;
    seen.took.sort();
    let took = |part: usize| seen.took.get(seen.took.len() * part / 100).copied();
    let (width, height) = seen.size;
    println!(
        "{} pictures of {width} by {height}: half took {:?}, 99% {:?}",
        seen.took.len(),
        took(50),
        took(99)
    );
    let mut picture = format!("P6 {width} {height} 255\n").into_bytes();
    picture.extend(&seen.last);
    std::fs::write(file, picture)?;
    Ok(())
}
