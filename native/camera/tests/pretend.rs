//! With the pretend camera of Linux's kernel (`vivid`), in a virtual machine: `camera/try.sh` runs it there.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::mpsc::{Receiver, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use voicaw_camera::{Error, Filming, Seen, cameras};

/// How large it was, and its brightness and colour in the middle of the first of the bars it shows.
type Got = ((u32, u32), [u8; 3]);

fn film(chosen: Option<&str>) -> Result<(Filming, Receiver<Option<Got>>), Error> {
    let (say, said) = channel();
    let filming = Filming::start(chosen, move |seen| {
        let got = match seen {
            Seen::Lost => None,
            Seen::Picture(it) => {
                let (across, down) = (it.size.0 as usize / 16, it.size.1 as usize / 2);
                let colour = down / 2 * it.row + (across & !1);
                let bright = it.brightness[down * it.row + across];
                Some((it.size, [bright, it.colour[colour], it.colour[colour + 1]]))
            }
        };
        let _ = say.send(got);
    })?;
    Ok((filming, said))
}

#[test]
#[ignore = "needs a pretend camera: camera/try.sh"]
fn it_films() {
    let all = cameras();
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|it| it.name.starts_with("vivid")), "{all:?}");
    assert_ne!(all[0].id, all[1].id);

    let (filming, said) = film(Some(&all[1].id)).unwrap();
    let start = Instant::now();
    let got: Vec<_> = said.iter().take(60).map(Option::unwrap).collect();
    let took = start.elapsed().as_secs_f64();
    assert!(got.iter().all(|it| it.0 == (1280, 720)), "{:?}", got[0]);
    // 75 % white, without any colour.
    let [bright, blue, red] = got[30].1;
    assert!(bright.abs_diff(180) < 6 && blue.abs_diff(128) < 4 && red.abs_diff(128) < 4);
    assert!((1.5..4.).contains(&took), "{took}");

    drop(filming);
    while said.try_recv().is_ok() {}
    // At once again, and one that isn't there: another is taken.
    let (filming, said) = film(Some("another (usb)")).unwrap();
    assert!(said.recv().unwrap().is_some());

    // Somebody else has both now.
    let (other, _) = film(Some(&all[1].id)).unwrap();
    assert_eq!(film(None).err(), Some(Error::Busy));
    drop(other);

    // Unplugged, both at once: they're one device. Its name has to come in one piece.
    let mut control =
        OpenOptions::new().write(true).open("/sys/bus/platform/drivers/vivid/unbind").unwrap();
    control.write_all(b"vivid.0").unwrap();
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        match said.try_recv() {
            Ok(None) => break,
            Ok(Some(_)) => {}
            Err(_) => sleep(Duration::from_millis(20)),
        }
        assert!(Instant::now() < until, "nobody says it's gone");
    }
    drop(filming);
    assert_eq!(film(None).err(), Some(Error::NoCamera));
    assert_eq!(cameras(), []);
}
